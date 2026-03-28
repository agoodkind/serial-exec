use crate::error::SerialExecError;
use dirs::config_dir;
use serde::Deserialize;
use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Deserialize)]
pub struct Config {
    pub hosts: HashMap<String, HostConfig>,
}

#[derive(Debug, Deserialize, Clone, PartialEq)]
pub struct HostConfig {
    pub device: String,

    #[serde(default = "default_baud")]
    pub baud: u32,

    pub prompt: Option<String>,
    pub user: Option<String>,
    pub password: Option<String>,
}

fn default_baud() -> u32 {
    115_200
}

impl HostConfig {
    pub fn socket_path(&self) -> &str {
        self.device.strip_prefix("unix://").unwrap_or(&self.device)
    }

    /// True when the configured device should use a Unix domain socket.
    pub fn is_unix_socket(&self) -> bool {
        #[cfg(unix)]
        {
            if self.device.starts_with("unix://") {
                return true;
            }
            if self.device.starts_with("/dev/") {
                return false;
            }
            if !self.device.starts_with('/') {
                return false;
            }
            let path = Path::new(self.socket_path());
            if path.exists()
                && let Ok(meta) = fs::metadata(path)
            {
                use std::os::unix::fs::FileTypeExt;
                return meta.file_type().is_socket();
            }
            false
        }
        #[cfg(not(unix))]
        {
            false
        }
    }
}

pub fn load_config(host_file: Option<&Path>) -> Result<Config, SerialExecError> {
    let path = resolve_config_path(host_file);
    match path {
        Some(path) => {
            let contents = fs::read_to_string(&path)?;
            let config = toml::from_str::<Config>(&contents).map_err(|source| {
                SerialExecError::ConfigLoad {
                    path: path.display().to_string(),
                    source,
                }
            })?;

            Ok(config)
        }
        None => Ok(Config {
            hosts: HashMap::new(),
        }),
    }
}

fn resolve_config_path(host_file: Option<&Path>) -> Option<PathBuf> {
    if let Some(path) = host_file {
        return Some(path.to_path_buf());
    }

    if let Ok(path) = env::var("SERIAL_EXEC_CONFIG")
        && !path.is_empty()
    {
        return Some(PathBuf::from(path));
    }

    config_dir().map(|base| base.join("serial-exec").join("hosts.toml"))
}

impl Config {
    pub fn get_host(&self, name: &str) -> Option<&HostConfig> {
        self.hosts.get(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_config_defaults() {
        let contents = "[hosts.vault]\ndevice = \"/dev/ttyUSB0\"\n";

        let config = toml::from_str::<Config>(contents).expect("parse config");
        let host = config.hosts.get("vault").expect("host missing");

        assert_eq!(host.device, "/dev/ttyUSB0");
        assert_eq!(host.baud, 115_200);
        assert_eq!(host.password, None);
    }

    #[test]
    fn parse_config_password() {
        let contents = r#"
[hosts.qemu]
device = "unix:///var/run/qemu-server/101.serial0"
user = "root"
password = "secret"
"#;

        let config = toml::from_str::<Config>(contents).expect("parse config");
        let host = config.hosts.get("qemu").expect("host missing");

        assert_eq!(host.device, "unix:///var/run/qemu-server/101.serial0");
        assert_eq!(host.user.as_deref(), Some("root"));
        assert_eq!(host.password.as_deref(), Some("secret"));
    }

    #[test]
    fn get_host_uses_mapping() {
        let contents = "[hosts.one]\ndevice = \"/dev/ttyS0\"\nbaud = 9600\n";

        let config = toml::from_str::<Config>(contents).expect("parse config");
        let host = config.get_host("one").expect("host missing");

        assert_eq!(host.device, "/dev/ttyS0");
        assert_eq!(host.baud, 9600);
        assert_eq!(host.password, None);
        assert_eq!(config.get_host("missing"), None);
    }

    #[test]
    fn socket_path_strips_unix_prefix() {
        let host = HostConfig {
            device: "unix:///tmp/foo.sock".to_string(),
            baud: 115_200,
            prompt: None,
            user: None,
            password: None,
        };
        assert_eq!(host.socket_path(), "/tmp/foo.sock");
    }

    #[test]
    fn socket_path_without_prefix() {
        let host = HostConfig {
            device: "/dev/ttyUSB0".to_string(),
            baud: 115_200,
            prompt: None,
            user: None,
            password: None,
        };
        assert_eq!(host.socket_path(), "/dev/ttyUSB0");
    }

    #[cfg(unix)]
    #[test]
    fn is_unix_socket_unix_prefix() {
        let host = HostConfig {
            device: "unix:///nonexistent/path".to_string(),
            baud: 115_200,
            prompt: None,
            user: None,
            password: None,
        };
        assert!(host.is_unix_socket());
    }

    #[test]
    fn is_unix_socket_dev_serial() {
        let host = HostConfig {
            device: "/dev/ttyUSB0".to_string(),
            baud: 115_200,
            prompt: None,
            user: None,
            password: None,
        };
        assert!(!host.is_unix_socket());
    }

    #[cfg(unix)]
    #[test]
    fn is_unix_socket_existing_socket_file() -> Result<(), Box<dyn std::error::Error>> {
        use uuid::Uuid;

        // Short path under /tmp: macOS limits Unix socket path length (SUN_LEN).
        let path = std::path::PathBuf::from(format!("/tmp/se-{}.sock", Uuid::new_v4()));
        let listener = std::os::unix::net::UnixListener::bind(&path)?;

        let host = HostConfig {
            device: path.to_string_lossy().into_owned(),
            baud: 115_200,
            prompt: None,
            user: None,
            password: None,
        };
        assert!(host.is_unix_socket());
        drop(listener);
        let _ = std::fs::remove_file(&path);
        Ok(())
    }
}
