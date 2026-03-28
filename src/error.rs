use thiserror::Error;

#[derive(Debug, Error)]
pub enum SerialExecError {
    #[error("host {0} not found in config")]
    HostNotFound(String),

    #[error("serial port {device}: {source}")]
    SerialOpen {
        device: String,
        source: std::io::Error,
    },

    #[error("timeout after {elapsed_ms}ms waiting for sentinel")]
    SentinelTimeout { elapsed_ms: u64 },

    #[error("config file {path}: {source}")]
    ConfigLoad {
        path: String,
        source: toml::de::Error,
    },

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}
