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
}

fn default_baud() -> u32 {
    115_200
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
    }

    #[test]
    fn get_host_uses_mapping() {
        let contents = "[hosts.one]\ndevice = \"/dev/ttyS0\"\nbaud = 9600\n";

        let config = toml::from_str::<Config>(contents).expect("parse config");
        let host = config.get_host("one").expect("host missing");

        assert_eq!(host.device, "/dev/ttyS0");
        assert_eq!(host.baud, 9600);
        assert_eq!(config.get_host("missing"), None);
    }
}
