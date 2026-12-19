use std::net::SocketAddr;

use nada_infra::{env_optional, telemetry};
use nada_server::config::{Config, HttpConfig};
use nada_server::sync::SyncHub;

/// Buka soket server. Alamat `[::]` menerima IPv6 dan IPv4 sekaligus: tanpa ini, klien Windows yang
/// menghubungi `localhost` menunggu percobaan IPv6 gagal dulu di setiap koneksi baru.
fn listen(address: SocketAddr) -> std::io::Result<tokio::net::TcpListener> {
    use socket2::{Domain, Socket, Type};
    let open = |address: SocketAddr| -> std::io::Result<tokio::net::TcpListener> {
        let socket = Socket::new(Domain::for_address(address), Type::STREAM, None)?;
        if address.is_ipv6() {
            socket.set_only_v6(false)?;
        }
        // Di Unix, server yang baru dihentikan masih menahan port sebentar.
        #[cfg(unix)]
        socket.set_reuse_address(true)?;
        socket.set_nonblocking(true)?;
        socket.bind(&address.into())?;
        socket.listen(1024)?;
        tokio::net::TcpListener::from_std(socket.into())
    };
    match open(address) {
        // Mesin tanpa IPv6, misalnya sebagian container.
        Err(err) if address.is_ipv6() && err.kind() != std::io::ErrorKind::AddrInUse => {
            open(SocketAddr::from(([0, 0, 0, 0], address.port())))
        }
        result => result,
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // `nada-server openapi` mencetak spesifikasi OpenAPI untuk membangkitkan tipe klien.
    if std::env::args().nth(1).as_deref() == Some("openapi") {
        println!("{}", nada_server::routes::openapi().to_pretty_json()?);
        return Ok(());
    }
    dotenvy::dotenv().ok();
    let _telemetry = telemetry::init("nada-server")?;

    let http = HttpConfig::from_env()?;
    let bind = http.bind;
    let app = if env_optional("DATABASE_URL").is_some() {
        let state = nada_server::bootstrap(Config::from_env(http)?).await?;
        tokio::spawn(SyncHub::run_subscriber(state.clone()));
        nada_server::routes::build(state)
    } else {
        tracing::info!("DATABASE_URL kosong: hanya katalog YouTube Music yang dilayani, tanpa akun");
        nada_server::routes::catalog_only(&http, Default::default())
    };
    let listener = listen(bind)?;
    tracing::info!(%bind, "server Nada berjalan");
    axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>())
        .with_graceful_shutdown(async {
            telemetry::shutdown_signal().await;
            tracing::info!("menghentikan server");
        })
        .await?;
    Ok(())
}
