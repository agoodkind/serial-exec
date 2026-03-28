use crate::error::SerialExecError;
use crate::transport::Transport;
use crossterm::terminal::{disable_raw_mode, enable_raw_mode};
use std::io::Error;
use std::io::{self, Read, Write};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::thread;
use std::time::Duration;

struct RawModeGuard;

impl Drop for RawModeGuard {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
    }
}

type TransportBox = Box<dyn Transport + Send>;

fn lock_conn(
    port: &Arc<Mutex<TransportBox>>,
) -> Result<std::sync::MutexGuard<'_, TransportBox>, SerialExecError> {
    port.lock()
        .map_err(|_| SerialExecError::Io(Error::other("serial connection lock was poisoned")))
}

pub fn run_shell(port: Arc<Mutex<TransportBox>>) -> Result<(), SerialExecError> {
    enable_raw_mode()?;
    let _guard = RawModeGuard;

    let running = Arc::new(AtomicBool::new(false));
    let running_writer = Arc::clone(&running);
    let running_reader = Arc::clone(&running);

    let stdin_port = Arc::clone(&port);
    let stdout_port = Arc::clone(&port);

    let stdin_handle = thread::spawn(move || -> Result<(), SerialExecError> {
        let mut stdin = io::stdin();
        let mut buffer = [0u8; 1];

        loop {
            let count = stdin.read(&mut buffer).map_err(SerialExecError::Io)?;
            if count == 0 {
                thread::sleep(Duration::from_millis(10));
                continue;
            }

            if buffer[0] == 0x1d {
                running_writer.store(true, Ordering::SeqCst);
                break;
            }

            {
                let mut serial = lock_conn(&stdin_port)?;
                serial.write_bytes(&buffer)?;
            }
        }

        Ok(())
    });

    let stdout_handle = thread::spawn(move || -> Result<(), SerialExecError> {
        let mut stdout = io::stdout();
        let mut local_buffer = Vec::new();

        loop {
            {
                let mut serial = lock_conn(&stdout_port)?;
                local_buffer.clear();
                serial.read_available(&mut local_buffer)?;
            }

            if !local_buffer.is_empty() {
                stdout
                    .write_all(&local_buffer)
                    .map_err(SerialExecError::Io)?;
                stdout.flush().map_err(SerialExecError::Io)?;
            }

            if running_reader.load(Ordering::SeqCst) {
                break;
            }

            thread::sleep(Duration::from_millis(10));
        }

        Ok(())
    });

    match stdin_handle.join() {
        Ok(result) => {
            result?;
        }
        Err(_) => {
            return Err(SerialExecError::Io(Error::other("stdin thread panicked")));
        }
    }

    match stdout_handle.join() {
        Ok(result) => {
            result?;
        }
        Err(_) => {
            return Err(SerialExecError::Io(Error::other(
                "serial reader thread panicked",
            )));
        }
    }

    Ok(())
}
