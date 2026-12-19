//! Log terstruktur, jejak OpenTelemetry, dan sinyal berhenti yang dipakai bersama server dan worker.

use opentelemetry::trace::TracerProvider as _;
use opentelemetry_sdk::Resource;
use opentelemetry_sdk::trace::SdkTracerProvider;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::{EnvFilter, Layer};

use crate::env_optional;

/// Mengirim sisa jejak saat proses selesai; simpan sampai akhir `main`.
#[must_use = "jejak terakhir hilang bila guard langsung dibuang"]
pub struct TelemetryGuard(Option<SdkTracerProvider>);

impl Drop for TelemetryGuard {
    fn drop(&mut self) {
        if let Some(provider) = self.0.take() {
            let _ = provider.shutdown();
        }
    }
}

/// `RUST_LOG` mengatur tingkat log, `LOG_FORMAT=json` mengubahnya menjadi JSON. Jejak dikirim lewat
/// OTLP/HTTP hanya bila `OTEL_EXPORTER_OTLP_ENDPOINT` diisi; variabel `OTEL_*` standar lain ikut
/// berlaku.
pub fn init(service: &'static str) -> anyhow::Result<TelemetryGuard> {
    let provider = match env_optional("OTEL_EXPORTER_OTLP_ENDPOINT") {
        Some(_) => {
            let exporter = opentelemetry_otlp::SpanExporter::builder().with_http().build()?;
            let resource = Resource::builder().with_service_name(service).build();
            Some(SdkTracerProvider::builder().with_resource(resource).with_batch_exporter(exporter).build())
        }
        None => None,
    };
    let otel = provider.as_ref().map(|p| tracing_opentelemetry::layer().with_tracer(p.tracer(service)));
    let json = env_optional("LOG_FORMAT").is_some_and(|v| v == "json");
    let console =
        if json { tracing_subscriber::fmt::layer().json().boxed() } else { tracing_subscriber::fmt::layer().boxed() };
    tracing_subscriber::registry()
        .with(EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")))
        .with(otel)
        .with(console)
        .init();
    Ok(TelemetryGuard(provider))
}

/// Selesai saat proses diminta berhenti: Ctrl+C, atau SIGTERM dari Docker dan Kubernetes.
pub async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut signal) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            signal.recv().await;
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        () = ctrl_c => {},
        () = terminate => {},
    }
}
