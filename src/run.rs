use crate::config::HostConfig;
use crate::error::SerialExecError;
use crate::serial::Conn;
use regex::Regex;
use std::thread;
use std::time::{Duration, Instant};
use uuid::Uuid;

pub struct RunResult {
    pub stdout: String,
    pub exit_code: Option<i32>,
    pub elapsed: Duration,
    pub device: String,
}

pub fn run_command(
    conn: &mut Conn,
    host_config: &HostConfig,
    command: &str,
    timeout: Duration,
) -> Result<RunResult, SerialExecError> {
    let start = Instant::now();
    wakeup(conn, Duration::from_secs(2))?;

    let sentinel = format!("SERIAL_EXEC_DONE_{}", Uuid::new_v4());
    let echo_command = format!("{}; echo \"SERIAL_EXEC_RC=$?\"; echo {}", command, sentinel);

    conn.write_line(&echo_command)?;

    let raw_output = read_until_sentinel(conn, &sentinel, timeout, host_config.prompt.as_deref())?;

    let elapsed = start.elapsed();
    let (stdout, exit_code) = parse_run_output(&raw_output, &echo_command, &sentinel);

    Ok(RunResult {
        stdout,
        exit_code,
        elapsed,
        device: host_config.device.clone(),
    })
}

pub fn wakeup(conn: &mut Conn, probe_timeout: Duration) -> Result<(), SerialExecError> {
    let start = Instant::now();
    conn.write_bytes(b"\r")?;

    if observed_bytes_within(conn, probe_timeout)? {
        return Ok(());
    }

    conn.write_bytes(b"\r")?;

    if observed_bytes_within(conn, probe_timeout)? {
        return Ok(());
    }

    Err(SerialExecError::SentinelTimeout {
        elapsed_ms: start.elapsed().as_millis() as u64,
    })
}

pub fn ping(conn: &mut Conn, timeout: Duration) -> Result<(), SerialExecError> {
    wakeup(conn, timeout)
}

fn observed_bytes_within(conn: &mut Conn, timeout: Duration) -> Result<bool, SerialExecError> {
    let deadline = Instant::now() + timeout;
    let mut buffer = Vec::new();

    loop {
        if conn.read_available(&mut buffer)? > 0 {
            return Ok(true);
        }

        if Instant::now() >= deadline {
            return Ok(false);
        }

        thread::sleep(Duration::from_millis(20));
    }
}

fn read_until_sentinel(
    conn: &mut Conn,
    sentinel: &str,
    timeout: Duration,
    prompt_pattern: Option<&str>,
) -> Result<String, SerialExecError> {
    let deadline = Instant::now() + timeout;
    let mut buffer = Vec::new();
    let mut prompt_seen = prompt_pattern.is_none();
    let prompt = prompt_pattern.and_then(|pattern| Regex::new(pattern).ok());
    let mut prompt_deadline: Option<Instant> = None;

    loop {
        let count = conn.read_available(&mut buffer)?;
        if count > 0 {
            let snapshot = String::from_utf8_lossy(&buffer);
            let sentinel_seen = snapshot.contains(sentinel);

            if sentinel_seen && !prompt_seen {
                if let Some(prompt_re) = &prompt {
                    if prompt_re.is_match(&snapshot) {
                        return Ok(snapshot.to_string());
                    }

                    if prompt_deadline.is_none() {
                        prompt_deadline = Some(Instant::now() + Duration::from_millis(250));
                    }
                } else {
                    prompt_seen = true;
                }
            }

            if sentinel_seen && prompt_seen {
                return Ok(snapshot.to_string());
            }

            if let Some(deadline) = prompt_deadline
                && Instant::now() >= deadline
            {
                return Ok(snapshot.to_string());
            }
        }

        if sentinel_seen(&buffer, sentinel) {
            if prompt_seen {
                return Ok(snapshot_for(&buffer));
            }

            if let Some(deadline) = prompt_deadline
                && Instant::now() >= deadline
            {
                return Ok(snapshot_for(&buffer));
            }
        }

        if Instant::now() >= deadline {
            return Err(SerialExecError::SentinelTimeout {
                elapsed_ms: timeout.as_millis() as u64,
            });
        }

        thread::sleep(Duration::from_millis(10));
    }
}

fn snapshot_for(buffer: &[u8]) -> String {
    String::from_utf8_lossy(buffer).to_string()
}

fn sentinel_seen(buffer: &[u8], sentinel: &str) -> bool {
    snapshot_for(buffer).contains(sentinel)
}

fn parse_run_output(raw: &str, echoed_command: &str, sentinel: &str) -> (String, Option<i32>) {
    let normalized = raw.replace("\r\n", "\n").replace('\r', "\n");
    let mut lines: Vec<&str> = normalized.lines().collect();

    while let Some(line) = lines.first() {
        if line.trim().is_empty() {
            lines.remove(0);
            continue;
        }

        break;
    }

    if lines
        .first()
        .is_some_and(|line| line.trim() == echoed_command)
    {
        lines.remove(0);
    }

    let sentinel_index = lines.iter().position(|line| line.contains(sentinel));
    let output_lines = match sentinel_index {
        Some(index) => &lines[..index],
        None => &lines,
    };

    let mut rc_index: Option<usize> = None;
    let mut exit_code = None;

    for (index, line) in output_lines.iter().enumerate().rev() {
        if let Some(raw_code) = line.trim().strip_prefix("SERIAL_EXEC_RC=") {
            rc_index = Some(index);
            exit_code = raw_code.parse::<i32>().ok();
            break;
        }
    }

    let mut output_end = output_lines.len();
    if let Some(index) = rc_index {
        output_end = index;
    }

    let stdout = output_lines[..output_end]
        .iter()
        .map(|line| line.trim_end())
        .collect::<Vec<_>>()
        .join("\n")
        .trim_end()
        .to_string();

    (stdout, exit_code)
}

#[cfg(test)]
mod tests {
    use super::parse_run_output;

    #[test]
    fn parse_output_keeps_command_result() {
        let raw = "qm list; echo \"SERIAL_EXEC_RC=$?\"; echo SERIAL_EXEC_DONE_abc\r\nhello\r\nSERIAL_EXEC_RC=0\r\nSERIAL_EXEC_DONE_abc\r\nroot@vault:~$ ";
        let (stdout, exit_code) = parse_run_output(
            raw,
            "qm list; echo \"SERIAL_EXEC_RC=$?\"; echo SERIAL_EXEC_DONE_abc",
            "SERIAL_EXEC_DONE_abc",
        );

        assert_eq!(stdout, "hello");
        assert_eq!(exit_code, Some(0));
    }

    #[test]
    fn parse_output_uses_last_rc_line() {
        let raw = "echo cmd\r\nSERIAL_EXEC_RC=2\r\nSERIAL_EXEC_RC=7\r\nSERIAL_EXEC_DONE_xyz\r\n";
        let (_, exit_code) = parse_run_output(
            raw,
            "cmd; echo \"SERIAL_EXEC_RC=$?\"; echo SERIAL_EXEC_DONE_xyz",
            "SERIAL_EXEC_DONE_xyz",
        );

        assert_eq!(exit_code, Some(7));
    }
}
