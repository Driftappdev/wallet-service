use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::{EnvFilter, Registry};

pub fn init_subscriber(service_name: String, env_filter: String) {
    let env_filter =
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(env_filter));

    let formatting_layer = tracing_subscriber::fmt::layer().json().flatten_event(true);

    Registry::default()
        .with(env_filter)
        .with(formatting_layer)
        .init();

    tracing::info!(service = %service_name, "telemetry initialized");
}
