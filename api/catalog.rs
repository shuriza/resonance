use nada_server::config::HttpConfig;
use tower::ServiceBuilder;
use vercel_runtime::{Error, axum::VercelLayer};

#[tokio::main]
async fn main() -> Result<(), Error> {
    let _telemetry = nada_infra::telemetry::init("nada-vercel")?;
    let mut config = HttpConfig::from_env()?;
    config.trusted_proxies = 1;
    let router = nada_server::routes::catalog_only(&config, Default::default());
    let service = ServiceBuilder::new().layer(VercelLayer::new()).service(router);
    vercel_runtime::run(service).await
}
