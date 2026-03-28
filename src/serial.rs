use crate::config::HostConfig;
use crate::error::SerialExecError;
use crate::transport::Transport;
use serial2::SerialPort;
use std::time::Duration;

pub struct SerialConn {
    port: SerialPort,
}

impl SerialConn {
    pub fn open(host: &HostConfig) -> Result<Self, SerialExecError> {
        let mut port = SerialPort::open(&host.device, host.baud).map_err(|source| {
            SerialExecError::SerialOpen {
                device: host.device.clone(),
                source,
            }
        })?;

        port.set_read_timeout(Duration::from_millis(100))?;
        port.set_write_timeout(Duration::from_secs(5))?;

        Ok(Self { port })
    }
}

impl Transport for SerialConn {
    fn write_line(&mut self, line: &str) -> Result<(), SerialExecError> {
        self.write_bytes(line.as_bytes())?;
        self.write_bytes(b"\r")
    }

    fn write_bytes(&mut self, bytes: &[u8]) -> Result<(), SerialExecError> {
        self.port.write_all(bytes)?;
        Ok(())
    }

    fn read_available(&mut self, buffer: &mut Vec<u8>) -> Result<usize, SerialExecError> {
        let mut temp = [0u8; 4096];
        match self.port.read(&mut temp) {
            Ok(count) => {
                if count > 0 {
                    buffer.extend_from_slice(&temp[..count]);
                }
                Ok(count)
            }
            Err(error) if error.kind() == std::io::ErrorKind::TimedOut => Ok(0),
            Err(error) => Err(SerialExecError::Io(error)),
        }
    }
}

#[cfg(target_os = "linux")]
#[cfg(test)]
mod tests {
    use super::*;
    use nix::pty::openpty;
    use nix::unistd::ttyname;
    use std::io::Write;
    use std::thread;
    use std::time::{Duration, Instant};

    #[test]
    fn conn_reads_from_pty_master() -> Result<(), Box<dyn std::error::Error>> {
        let pty = openpty(None, None)?;
        let slave_path = ttyname(&pty.slave)?;
        let slave_path = match slave_path.to_str() {
            Some(value) => value.to_owned(),
            None => return Err("pty slave path was not valid utf-8".into()),
        };

        let host = HostConfig {
            device: slave_path,
            baud: 115_200,
            prompt: None,
            user: None,
            password: None,
        };
        let mut conn = SerialConn::open(&host)?;
        let mut master = std::fs::File::from(pty.master);

        let expected = b"serial-exec-test\r\n";
        master.write_all(expected)?;
        master.flush()?;

        let mut buffer = Vec::new();
        let deadline = Instant::now() + Duration::from_millis(500);
        while Instant::now() < deadline {
            conn.read_available(&mut buffer)?;
            if buffer == expected || buffer.ends_with(expected) {
                return Ok(());
            }

            thread::sleep(Duration::from_millis(10));
        }

        Err(format!(
            "expected to read {:?} from pty-backed serial port",
            expected
        )
        .into())
    }
}
