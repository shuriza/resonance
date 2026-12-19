//! WebSocket `/v1/ws/sync`: melihat perangkat lain yang sedang aktif, mengendalikannya, dan
//! melanjutkan pemutaran dari perangkat lain.
//!
//! Server tetap stateless: dengan Redis, pesan antarperangkat disebar lewat pub/sub, kehadiran
//! perangkat disimpan di hash ber-TTL, dan state pemutaran terakhir di key Redis. Tanpa Redis
//! (pengembangan), semuanya disimpan di memori satu instance.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Mutex, RwLock};
use std::time::Duration;

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Query, State};
use axum::response::Response;
use futures::{SinkExt, StreamExt};
use nada_core::sync::{
    ClientMessage, DeviceInfo, MAX_MESSAGE_BYTES, PROTOCOL_VERSION, PlaybackState, ServerMessage, merge_state,
};
use redis::AsyncCommands;
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;
use uuid::Uuid;

use crate::error::ApiError;
use crate::state::AppState;

const CHANNEL_PREFIX: &str = "nada:sync:";
const PRESENCE_TTL_MS: u64 = 90_000;
const STATE_TTL_SECS: u64 = 7 * 24 * 3600;

struct LocalConn {
    conn_id: Uuid,
    device: DeviceInfo,
    tx: mpsc::Sender<ServerMessage>,
}

#[derive(Serialize, Deserialize)]
struct Envelope {
    user_id: Uuid,
    origin_conn: Uuid,
    /// Bila diisi, hanya perangkat ini yang menerima pesan.
    target_device: Option<String>,
    message: ServerMessage,
}

#[derive(Serialize, Deserialize)]
struct Presence {
    device: DeviceInfo,
    seen_ms: u64,
}

pub struct SyncHub {
    local: RwLock<HashMap<Uuid, Vec<LocalConn>>>,
    redis: Option<redis::aio::ConnectionManager>,
    redis_url: Option<String>,
    memory_state: Mutex<HashMap<Uuid, PlaybackState>>,
}

fn now_ms() -> u64 {
    (time::OffsetDateTime::now_utc().unix_timestamp_nanos() / 1_000_000) as u64
}

impl SyncHub {
    pub fn new(redis: Option<redis::aio::ConnectionManager>, redis_url: Option<String>) -> Self {
        Self { local: RwLock::new(HashMap::new()), redis, redis_url, memory_state: Mutex::new(HashMap::new()) }
    }

    /// Berlangganan pesan dari instance lain. Dijalankan sekali saat server mulai; tanpa Redis
    /// fungsi ini langsung selesai.
    pub async fn run_subscriber(state: AppState) {
        let Some(url) = state.sync.redis_url.clone() else { return };
        loop {
            match Self::subscribe_once(&state, &url).await {
                Ok(()) => tracing::warn!("langganan sinkronisasi Redis berakhir, menyambung ulang"),
                Err(err) => tracing::error!(%err, "langganan sinkronisasi Redis gagal, mencoba lagi"),
            }
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
    }

    async fn subscribe_once(state: &AppState, url: &str) -> redis::RedisResult<()> {
        let client = redis::Client::open(url)?;
        let mut pubsub = client.get_async_pubsub().await?;
        pubsub.psubscribe(format!("{CHANNEL_PREFIX}*")).await?;
        let mut messages = pubsub.on_message();
        while let Some(msg) = messages.next().await {
            let payload: Vec<u8> = msg.get_payload_bytes().to_vec();
            match serde_json::from_slice::<Envelope>(&payload) {
                Ok(env) => state.sync.dispatch_local(&env),
                Err(err) => tracing::warn!(%err, "pesan sinkronisasi tidak bisa dibaca"),
            }
        }
        Ok(())
    }

    fn dispatch_local(&self, env: &Envelope) {
        let Ok(local) = self.local.read() else { return };
        let Some(conns) = local.get(&env.user_id) else { return };
        for conn in conns {
            if conn.conn_id == env.origin_conn {
                continue;
            }
            if env.target_device.as_ref().is_some_and(|t| *t != conn.device.device_id) {
                continue;
            }
            // Klien lambat dilewati; state berikutnya akan menyusul.
            let _ = conn.tx.try_send(env.message.clone());
        }
    }

    async fn publish(&self, env: Envelope) {
        match &self.redis {
            Some(conn) => {
                let mut conn = conn.clone();
                let channel = format!("{CHANNEL_PREFIX}{}", env.user_id);
                let payload = serde_json::to_string(&env).expect("Envelope selalu bisa diserialisasi");
                if let Err(err) = conn.publish::<_, _, ()>(channel, payload).await {
                    tracing::warn!(%err, "gagal menyebar pesan sinkronisasi");
                }
            }
            None => self.dispatch_local(&env),
        }
    }

    fn register(&self, user_id: Uuid, conn: LocalConn) {
        if let Ok(mut local) = self.local.write() {
            local.entry(user_id).or_default().push(conn);
        }
    }

    /// Lepas satu koneksi. Mengembalikan `true` bila perangkat itu masih tersambung lewat koneksi lain.
    fn unregister(&self, user_id: Uuid, conn_id: Uuid, device_id: &str) -> bool {
        let Ok(mut local) = self.local.write() else { return false };
        let Some(conns) = local.get_mut(&user_id) else { return false };
        conns.retain(|c| c.conn_id != conn_id);
        let still_connected = conns.iter().any(|c| c.device.device_id == device_id);
        if conns.is_empty() {
            local.remove(&user_id);
        }
        still_connected
    }

    async fn touch_presence(&self, user_id: Uuid, device: &DeviceInfo) {
        let Some(conn) = &self.redis else { return };
        let mut conn = conn.clone();
        let key = format!("{CHANNEL_PREFIX}presence:{user_id}");
        let value = serde_json::to_string(&Presence { device: device.clone(), seen_ms: now_ms() }).unwrap_or_default();
        let result: redis::RedisResult<()> = redis::pipe()
            .hset(&key, &device.device_id, value)
            .ignore()
            .expire(&key, 180)
            .ignore()
            .query_async(&mut conn)
            .await;
        if let Err(err) = result {
            tracing::warn!(%err, "gagal memperbarui kehadiran perangkat");
        }
    }

    async fn clear_presence(&self, user_id: Uuid, device_id: &str) {
        let Some(conn) = &self.redis else { return };
        let mut conn = conn.clone();
        let _: redis::RedisResult<()> = conn.hdel(format!("{CHANNEL_PREFIX}presence:{user_id}"), device_id).await;
    }

    /// Perangkat yang sedang tersambung. Beberapa tab di satu browser berbagi ID perangkat dan
    /// dihitung satu.
    pub async fn devices(&self, user_id: Uuid) -> Vec<DeviceInfo> {
        let mut found: BTreeMap<String, DeviceInfo> = BTreeMap::new();
        if let Some(conn) = &self.redis {
            let mut conn = conn.clone();
            let all: HashMap<String, String> =
                conn.hgetall(format!("{CHANNEL_PREFIX}presence:{user_id}")).await.unwrap_or_default();
            let fresh_after = now_ms().saturating_sub(PRESENCE_TTL_MS);
            for presence in all.values().filter_map(|v| serde_json::from_str::<Presence>(v).ok()) {
                if presence.seen_ms >= fresh_after {
                    found.insert(presence.device.device_id.clone(), presence.device);
                }
            }
        }
        if let Ok(local) = self.local.read() {
            for conn in local.get(&user_id).into_iter().flatten() {
                found.insert(conn.device.device_id.clone(), conn.device.clone());
            }
        }
        let mut devices: Vec<DeviceInfo> = found.into_values().collect();
        devices.sort_by(|a, b| a.name.cmp(&b.name));
        devices
    }

    pub async fn last_state(&self, user_id: Uuid) -> Option<PlaybackState> {
        match &self.redis {
            Some(conn) => {
                let mut conn = conn.clone();
                let raw: Option<String> = conn.get(format!("{CHANNEL_PREFIX}state:{user_id}")).await.ok().flatten();
                raw.and_then(|r| serde_json::from_str(&r).ok())
            }
            None => self.memory_state.lock().ok()?.get(&user_id).cloned(),
        }
    }

    async fn store_state(&self, user_id: Uuid, incoming: PlaybackState) -> PlaybackState {
        let previous = self.last_state(user_id).await;
        let merged = merge_state(previous.as_ref(), incoming);
        match &self.redis {
            Some(conn) => {
                let mut conn = conn.clone();
                let raw = serde_json::to_string(&merged).unwrap_or_default();
                let result: redis::RedisResult<()> =
                    conn.set_ex(format!("{CHANNEL_PREFIX}state:{user_id}"), raw, STATE_TTL_SECS).await;
                if let Err(err) = result {
                    tracing::warn!(%err, "gagal menyimpan state pemutaran");
                }
            }
            None => {
                if let Ok(mut map) = self.memory_state.lock() {
                    map.insert(user_id, merged.clone());
                }
            }
        }
        merged
    }
}

#[derive(Deserialize)]
pub struct WsParams {
    /// Access token; browser tidak bisa mengirim header Authorization saat membuka WebSocket.
    token: String,
}

pub async fn ws_handler(
    State(state): State<AppState>,
    Query(params): Query<WsParams>,
    ws: WebSocketUpgrade,
) -> Result<Response, ApiError> {
    let claims = state.tokens.verify_access(&params.token)?;
    let user_id = claims.sub;
    Ok(ws
        .max_message_size(MAX_MESSAGE_BYTES)
        .max_frame_size(MAX_MESSAGE_BYTES)
        .on_upgrade(move |socket| run_connection(state, user_id, claims.exp, socket)))
}

fn text(message: &ServerMessage) -> Message {
    Message::Text(serde_json::to_string(message).expect("ServerMessage selalu bisa diserialisasi").into())
}

fn error_message(code: &str, message: &str) -> ServerMessage {
    ServerMessage::Error { code: code.into(), message: message.into() }
}

/// Soket tidak hidup lebih lama dari token yang membukanya (`token_exp`, detik Unix). Klien menyambung
/// lagi dengan token baru, sehingga sesi yang dicabut juga berhenti menerima pembaruan.
async fn run_connection(state: AppState, user_id: Uuid, token_exp: i64, socket: WebSocket) {
    let (mut sink, mut stream) = socket.split();

    // Pesan pertama wajib `hello` berisi identitas perangkat.
    let hello = tokio::time::timeout(Duration::from_secs(10), stream.next()).await;
    let device = match hello {
        Ok(Some(Ok(Message::Text(raw)))) => match serde_json::from_str::<ClientMessage>(raw.as_str()) {
            Ok(ClientMessage::Hello { device, protocol }) if protocol == PROTOCOL_VERSION => device,
            Ok(ClientMessage::Hello { .. }) => {
                let _ = sink.send(text(&error_message("unsupported_protocol", "update the app"))).await;
                return;
            }
            _ => {
                let _ = sink.send(text(&error_message("hello_required", "first message must be hello"))).await;
                return;
            }
        },
        _ => return,
    };
    if device.device_id.is_empty() || device.device_id.len() > 64 || device.name.chars().count() > 100 {
        let _ = sink.send(text(&error_message("invalid_device", "invalid device info"))).await;
        return;
    }

    let conn_id = Uuid::new_v4();
    let (tx, mut rx) = mpsc::channel::<ServerMessage>(64);
    state.sync.register(user_id, LocalConn { conn_id, device: device.clone(), tx: tx.clone() });
    state.sync.touch_presence(user_id, &device).await;
    tracing::debug!(%user_id, device = %device.device_id, "perangkat tersambung ke sinkronisasi");

    let welcome = ServerMessage::Welcome {
        devices: state.sync.devices(user_id).await,
        last_state: state.sync.last_state(user_id).await.map(Box::new),
    };
    if sink.send(text(&welcome)).await.is_err() {
        cleanup(&state, user_id, conn_id, &device).await;
        return;
    }
    announce_devices(&state, user_id, conn_id).await;

    let writer = tokio::spawn(async move {
        let mut keepalive = tokio::time::interval(Duration::from_secs(30));
        keepalive.tick().await;
        loop {
            tokio::select! {
                msg = rx.recv() => match msg {
                    Some(msg) => if sink.send(text(&msg)).await.is_err() { break },
                    None => break,
                },
                _ = keepalive.tick() => if sink.send(Message::Ping(Vec::new().into())).await.is_err() { break },
            }
        }
    });

    let mut presence_tick = tokio::time::interval(Duration::from_secs(30));
    presence_tick.tick().await;
    let expired = tokio::time::sleep(Duration::from_secs((token_exp - nada_infra::now_unix()).max(0) as u64));
    tokio::pin!(expired);
    loop {
        tokio::select! {
            () = &mut expired => break,
            incoming = stream.next() => {
                let Some(Ok(message)) = incoming else { break };
                match message {
                    Message::Text(raw) => handle_client_message(&state, user_id, conn_id, &device, raw.as_str(), &tx).await,
                    Message::Close(_) => break,
                    _ => {}
                }
            }
            _ = presence_tick.tick() => state.sync.touch_presence(user_id, &device).await,
        }
    }

    writer.abort();
    cleanup(&state, user_id, conn_id, &device).await;
}

async fn cleanup(state: &AppState, user_id: Uuid, conn_id: Uuid, device: &DeviceInfo) {
    if !state.sync.unregister(user_id, conn_id, &device.device_id) {
        state.sync.clear_presence(user_id, &device.device_id).await;
    }
    announce_devices(state, user_id, conn_id).await;
    tracing::debug!(%user_id, device = %device.device_id, "perangkat terputus dari sinkronisasi");
}

async fn announce_devices(state: &AppState, user_id: Uuid, origin_conn: Uuid) {
    let devices = state.sync.devices(user_id).await;
    state
        .sync
        .publish(Envelope { user_id, origin_conn, target_device: None, message: ServerMessage::Devices { devices } })
        .await;
}

async fn handle_client_message(
    state: &AppState,
    user_id: Uuid,
    conn_id: Uuid,
    device: &DeviceInfo,
    raw: &str,
    reply: &mpsc::Sender<ServerMessage>,
) {
    let message = match serde_json::from_str::<ClientMessage>(raw) {
        Ok(m) => m,
        Err(_) => {
            let _ = reply.try_send(error_message("invalid_message", "could not parse message"));
            return;
        }
    };
    match message {
        ClientMessage::Ping => {
            let _ = reply.try_send(ServerMessage::Pong);
        }
        ClientMessage::Hello { .. } => {}
        ClientMessage::State { state: mut playback } => {
            if playback.device_id != device.device_id {
                let _ = reply.try_send(error_message("device_mismatch", "state must come from this device"));
                return;
            }
            if let Err(err) = playback.validate() {
                let _ = reply.try_send(error_message("invalid_state", &err.to_string()));
                return;
            }
            playback.updated_at_ms = now_ms();
            let stored = state.sync.store_state(user_id, *playback).await;
            state
                .sync
                .publish(Envelope {
                    user_id,
                    origin_conn: conn_id,
                    target_device: None,
                    message: ServerMessage::State { state: Box::new(stored) },
                })
                .await;
        }
        ClientMessage::Command { target_device_id, command } => {
            state
                .sync
                .publish(Envelope {
                    user_id,
                    origin_conn: conn_id,
                    target_device: Some(target_device_id),
                    message: ServerMessage::Command { from_device_id: device.device_id.clone(), command },
                })
                .await;
        }
    }
}
