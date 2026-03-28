use crate::error::SerialExecError;
use crate::transport::Transport;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::time::Duration;

pub struct UnixConn {
    stream: UnixStream,
}

impl UnixConn {
    pub fn open(path: &str) -> Result<Self, SerialExecError> {
        let stream = UnixStream::connect(path).map_err(|source| SerialExecError::SerialOpen {
            device: path.to_string(),
            source,
        })?;
        stream.set_read_timeout(Some(Duration::from_millis(100)))?;
        stream.set_write_timeout(Some(Duration::from_secs(5)))?;
        Ok(Self { stream })
    }
}

impl Transport for UnixConn {
    fn write_bytes(&mut self, bytes: &[u8]) -> Result<(), SerialExecError> {
        self.stream.write_all(bytes)?;
        Ok(())
    }

    fn write_line(&mut self, line: &str) -> Result<(), SerialExecError> {
        self.write_bytes(line.as_bytes())?;
        self.write_bytes(b"\r")
    }

    fn read_available(&mut self, buffer: &mut Vec<u8>) -> Result<usize, SerialExecError> {
        let mut temp = [0u8; 4096];
        match self.stream.read(&mut temp) {
            Ok(0) => Ok(0),
            Ok(count) => {
                buffer.extend_from_slice(&temp[..count]);
                Ok(count)
            }
            Err(error)
                if error.kind() == std::io::ErrorKind::WouldBlock
                    || error.kind() == std::io::ErrorKind::TimedOut =>
            {
                Ok(0)
            }
            Err(error) => Err(SerialExecError::Io(error)),
        }
    }
}
