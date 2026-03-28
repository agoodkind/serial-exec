use crate::error::SerialExecError;

pub trait Transport: Send {
    fn write_bytes(&mut self, bytes: &[u8]) -> Result<(), SerialExecError>;
    fn write_line(&mut self, line: &str) -> Result<(), SerialExecError>;
    fn read_available(&mut self, buffer: &mut Vec<u8>) -> Result<usize, SerialExecError>;
}
