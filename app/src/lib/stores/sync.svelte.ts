// Sinkronisasi antarperangkat lewat WebSocket `/v1/ws/sync`: daftar perangkat aktif, state
// pemutaran perangkat lain, perintah jarak jauh, dan "lanjutkan di sini".

import type { ClientMessage, DeviceInfo, PlaybackState, QueueItem, RemoteCommand, ServerMessage } from '#lib/wasm/nada-core/nada_core.js';
import { API_BASE } from '#lib/api/client.ts';
import { meApi } from '#lib/api/endpoints.ts';
import { deviceId, deviceName, platform } from '#lib/platform.ts';
import type { PlayerSnapshot } from '#lib/player/types.ts';
import { auth } from './auth.svelte.ts';
import { player } from './player.svelte.ts';

const PROTOCOL = 1;
/** State perangkat lain dianggap masih relevan selama satu hari. */
const REMOTE_STATE_MAX_AGE = 24 * 60 * 60 * 1000;

class SyncStore {
	devices = $state<DeviceInfo[]>([]);
	remote = $state<PlaybackState | null>(null);
	connected = $state(false);
	readonly myDeviceId = deviceId();
	#socket: WebSocket | null = null;
	#retryDelay = 1000;
	#retryTimer: ReturnType<typeof setTimeout> | undefined;
	#sentRevision = -1;
	#lastSent: { uid?: string; status?: string; at: number; positionMs: number } = { at: 0, positionMs: 0 };
	#wanted = false;

	get otherDevices(): DeviceInfo[] {
		return this.devices.filter((d) => d.deviceId !== this.myDeviceId);
	}

	/** State perangkat lain yang bisa dilanjutkan di sini. */
	get resumable(): PlaybackState | null {
		const remote = this.remote;
		if (!remote || remote.deviceId === this.myDeviceId || !remote.current) return null;
		if (Date.now() - (remote.updatedAtMs ?? 0) > REMOTE_STATE_MAX_AGE) return null;
		return remote;
	}

	deviceLabel(id: string): string {
		return this.devices.find((d) => d.deviceId === id)?.name ?? id.slice(0, 8);
	}

	start() {
		this.#wanted = true;
		this.#open();
		void meApi.registerDevice(this.myDeviceId, { platform: platform(), name: deviceName() }).catch(() => undefined);
	}

	stop() {
		this.#wanted = false;
		clearTimeout(this.#retryTimer);
		this.#socket?.close();
		this.#socket = null;
		this.connected = false;
		this.devices = [];
		this.remote = null;
	}

	#open() {
		const token = auth.token();
		if (!token || this.#socket) return;
		const url = `${API_BASE.replace(/^http/, 'ws')}/v1/ws/sync?token=${encodeURIComponent(token)}`;
		const socket = new WebSocket(url);
		let opened = false;
		this.#socket = socket;
		socket.onopen = () => {
			opened = true;
			this.connected = true;
			this.#retryDelay = 1000;
			this.#sentRevision = -1;
			this.#send({ type: 'hello', protocol: PROTOCOL, device: { deviceId: this.myDeviceId, name: deviceName(), platform: platform() } });
			void this.publish(player.snapshot, true);
		};
		socket.onmessage = (event) => {
			try {
				this.#handle(JSON.parse(event.data) as ServerMessage);
			} catch {
				// Pesan yang tidak dikenali diabaikan.
			}
		};
		socket.onclose = () => {
			this.connected = false;
			this.#socket = null;
			if (!this.#wanted) return;
			// Server menutup soket saat token kedaluwarsa, dan menolak token yang tidak lagi berlaku.
			this.#retryTimer = setTimeout(async () => {
				await (opened ? auth.ensureFresh() : auth.refresh());
				this.#open();
			}, this.#retryDelay);
			this.#retryDelay = Math.min(this.#retryDelay * 2, 30_000);
		};
	}

	#send(message: ClientMessage) {
		if (this.#socket?.readyState === WebSocket.OPEN) this.#socket.send(JSON.stringify(message));
	}

	#handle(message: ServerMessage) {
		switch (message.type) {
			case 'welcome':
				this.devices = message.devices;
				if (message.lastState && message.lastState.deviceId !== this.myDeviceId) this.remote = message.lastState;
				break;
			case 'devices':
				this.devices = message.devices;
				break;
			case 'state':
				if (message.state.deviceId !== this.myDeviceId) this.remote = message.state;
				break;
			case 'command':
				this.#execute(message.command);
				break;
			default:
				break;
		}
	}

	#execute(command: RemoteCommand) {
		switch (command.type) {
			case 'play':
				player.resume();
				break;
			case 'pause':
				player.pause();
				break;
			case 'next':
				player.next();
				break;
			case 'previous':
				player.previous();
				break;
			case 'seek':
				player.seek(command.positionMs);
				break;
		}
	}

	/** Kirim state perangkat ini. Dipanggil setiap snapshot pemutar berubah; dibatasi agar hemat. */
	async publish(snapshot: PlayerSnapshot, force = false) {
		if (!this.connected || !snapshot.current) return;
		const now = Date.now();
		const uid = snapshot.current.uid;
		const elapsed = now - this.#lastSent.at;
		const expected = this.#lastSent.positionMs + (this.#lastSent.status === 'playing' ? elapsed : 0);
		const jumped = Math.abs(snapshot.positionMs - expected) > 3000;
		const changed = uid !== this.#lastSent.uid || snapshot.status !== this.#lastSent.status;
		const queueChanged = snapshot.queueRevision !== this.#sentRevision;
		if (!force && !changed && !jumped && !queueChanged && elapsed < 15_000) return;
		if (snapshot.status === 'loading') return;
		this.#lastSent = { uid, status: snapshot.status, at: now, positionMs: snapshot.positionMs };
		const queue = queueChanged ? await player.queueSnapshot() : null;
		this.#sentRevision = snapshot.queueRevision;
		this.#send({
			type: 'state',
			state: {
				deviceId: this.myDeviceId,
				isPlaying: snapshot.status === 'playing',
				positionMs: Math.round(snapshot.positionMs),
				current: snapshot.current,
				queueRevision: snapshot.queueRevision,
				queue: queue ?? undefined,
				updatedAtMs: 0
			}
		});
	}

	command(targetDeviceId: string, command: RemoteCommand) {
		this.#send({ type: 'command', targetDeviceId, command });
	}

	/** Ambil alih antrean dan posisi dari perangkat lain, lalu jeda perangkat itu. */
	continueHere() {
		const remote = this.resumable;
		if (!remote) return;
		const queue = remote.queue;
		const items: QueueItem[] = queue ? queue.order.map((i) => queue.items[i]) : remote.current ? [remote.current] : [];
		const start = queue?.cursor ?? 0;
		if (!items.length) return;
		const elapsed = remote.isPlaying ? Date.now() - (remote.updatedAtMs ?? Date.now()) : 0;
		const position = Math.min(remote.positionMs + elapsed, remote.current?.track.durationMs ?? Number.MAX_SAFE_INTEGER);
		player.play(
			items.map((item) => item.track),
			start,
			queue?.context ?? null
		);
		setTimeout(() => player.seek(position), 600);
		if (remote.isPlaying) this.command(remote.deviceId, { type: 'pause' });
		this.remote = null;
	}
}

export const sync = new SyncStore();
