use crate::config::HostConfig;
use crate::error::SerialExecError;
use crate::transport::Transport;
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
    conn: &mut dyn Transport,
    host_config: &HostConfig,
    command: &str,
    timeout: Duration,
) -> Result<RunResult, SerialExecError> {
    let start = Instant::now();
    let auto_login_done = host_config.user.is_some() && host_config.password.is_some();

    if let (Some(user), Some(password)) = (&host_config.user, &host_config.password) {
        auto_login(conn, user, password, Duration::from_secs(2))?;
    }

    wakeup(conn, Duration::from_secs(2))?;

    let sentinel = format!("SERIAL_EXEC_DONE_{}", Uuid::new_v4());
    let echo_command = format!("{}; echo \"SERIAL_EXEC_RC=$?\"; echo {}", command, sentinel,);

    conn.write_line(&echo_command)?;

    let raw_output = read_until_sentinel(conn, &sentinel, timeout, host_config.prompt.as_deref())?;

    let elapsed = start.elapsed();
    let (stdout, exit_code) = parse_run_output(&raw_output, &echo_command, &sentinel);

    if auto_login_done {
        auto_logout(conn);
    }

    Ok(RunResult {
        stdout,
        exit_code,
        elapsed,
        device: host_config.device.clone(),
    })
}

fn auto_login(
    conn: &mut dyn Transport,
    user: &str,
    password: &str,
    timeout: Duration,
) -> Result<(), SerialExecError> {
    conn.write_bytes(b"\r")?;

    let deadline = Instant::now() + timeout;
    let mut buffer = Vec::new();

    loop {
        conn.read_available(&mut buffer)?;
        let text = String::from_utf8_lossy(&buffer);
        let lower = text.to_lowercase();

        if lower.contains("$ ") || lower.contains("# ") {
            return Ok(());
        }

        if lower.contains("login:") {
            conn.write_line(user)?;
            break;
        }

        if Instant::now() >= deadline {
            return Err(SerialExecError::SentinelTimeout {
                elapsed_ms: timeout.as_millis() as u64,
            });
        }

        thread::sleep(Duration::from_millis(50));
    }

    buffer.clear();
    let password_deadline = Instant::now() + Duration::from_secs(5);
    loop {
        conn.read_available(&mut buffer)?;
        let text = String::from_utf8_lossy(&buffer);

        if text.to_lowercase().contains("password:") {
            conn.write_line(password)?;
            thread::sleep(Duration::from_secs(1));
            let mut drain = Vec::new();
            for _ in 0..20 {
                conn.read_available(&mut drain)?;
                thread::sleep(Duration::from_millis(100));
            }
            return Ok(());
        }

        if Instant::now() >= password_deadline {
            return Err(SerialExecError::SentinelTimeout {
                elapsed_ms: Duration::from_secs(5).as_millis() as u64,
            });
        }

        thread::sleep(Duration::from_millis(50));
    }
}

fn auto_logout(conn: &mut dyn Transport) {
    let _ = conn.write_line("exit");
    let mut drain = Vec::new();
    for _ in 0..5 {
        let _ = conn.read_available(&mut drain);
        thread::sleep(Duration::from_millis(50));
    }
}

pub fn wakeup(conn: &mut dyn Transport, probe_timeout: Duration) -> Result<(), SerialExecError> {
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

pub fn ping(conn: &mut dyn Transport, timeout: Duration) -> Result<(), SerialExecError> {
    wakeup(conn, timeout)
}

fn observed_bytes_within(
    conn: &mut dyn Transport,
    timeout: Duration,
) -> Result<bool, SerialExecError> {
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
    conn: &mut dyn Transport,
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
        conn.read_available(&mut buffer)?;

        let snapshot = String::from_utf8_lossy(&buffer);
        let found = sentinel_on_own_line(&snapshot, sentinel);

        if found && !prompt_seen {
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

        if found && prompt_seen {
            return Ok(snapshot.to_string());
        }

        if let Some(pd) = prompt_deadline
            && Instant::now() >= pd
        {
            return Ok(snapshot.to_string());
        }

        if Instant::now() >= deadline {
            return Err(SerialExecError::SentinelTimeout {
                elapsed_ms: timeout.as_millis() as u64,
            });
        }

        thread::sleep(Duration::from_millis(10));
    }
}

fn sentinel_on_own_line(text: &str, sentinel: &str) -> bool {
    let cleaned = strip_ansi(text);
    let normalized = cleaned.replace("\r\n", "\n").replace('\r', "\n");
    normalized.lines().any(|line| line.trim() == sentinel)
}

fn strip_ansi(input: &str) -> String {
    let ansi_re = Regex::new(
        r"\x1b\[[\x30-\x3f]*[\x20-\x2f]*[\x40-\x7e]|\x1b\([A-Za-z]|\x1b\][^\x07]*\x07|\x08",
    )
    .expect("valid ansi regex");
    ansi_re.replace_all(input, "").to_string()
}

fn parse_run_output(raw: &str, _echoed_command: &str, sentinel: &str) -> (String, Option<i32>) {
    let cleaned = strip_ansi(raw);
    let normalized = cleaned.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = normalized.lines().collect();

    // Use the *last* line containing the sentinel, since the first
    // occurrence is typically the echoed command itself.
    let sentinel_index = lines.iter().rposition(|line| line.contains(sentinel));
    let end = sentinel_index.unwrap_or(lines.len());

    // The echoed command spans the first N lines (possibly wrapped by
    // the serial console at 80 columns). Find where `SERIAL_EXEC_DONE_`
    // first appears, then accumulate lines until the joined text
    // contains the full sentinel. Everything after that is real output.
    let framing_start = lines[..end]
        .iter()
        .position(|line| line.contains("SERIAL_EXEC_DONE_"));
    let start = match framing_start {
        Some(framing_index) => {
            let mut joined = String::new();
            let mut past = framing_index;
            for (index, line) in lines[framing_index..end].iter().enumerate() {
                joined.push_str(line);
                past = framing_index + index + 1;
                if joined.contains(sentinel) {
                    break;
                }
            }
            past
        }
        None => lines[..end]
            .iter()
            .position(|line| !line.trim().is_empty())
            .unwrap_or(0),
    };

    let output_lines = &lines[start..end];

    let mut rc_index: Option<usize> = None;
    let mut exit_code = None;

    for (index, line) in output_lines.iter().enumerate().rev() {
        if let Some(raw_code) = line.trim().strip_prefix("SERIAL_EXEC_RC=") {
            rc_index = Some(index);
            exit_code = raw_code.parse::<i32>().ok();
            break;
        }
    }

    let output_end = rc_index.unwrap_or(output_lines.len());

    let stdout = output_lines[..output_end]
        .iter()
        .map(|line| line.trim_end())
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string();

    (stdout, exit_code)
}

#[cfg(test)]
mod tests {
    use super::{parse_run_output, strip_ansi};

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
    fn parse_output_handles_wrapped_echo() {
        // Simulates an 80-col serial console wrapping the echoed command
        let raw = "qm list; echo \"SERIAL_EXEC_RC=$?\"; echo SERIAL_EXEC_DONE_abc12345678\r\n90\r\nhello world\r\nSERIAL_EXEC_RC=0\r\nSERIAL_EXEC_DONE_abc1234567890\r\nroot@vault:~$ ";
        let (stdout, exit_code) = parse_run_output(
            raw,
            "qm list; echo \"SERIAL_EXEC_RC=$?\"; echo SERIAL_EXEC_DONE_abc1234567890",
            "SERIAL_EXEC_DONE_abc1234567890",
        );

        assert_eq!(stdout, "hello world");
        assert_eq!(exit_code, Some(0));
    }

    #[test]
    fn parse_output_uses_last_rc_line() {
        let raw = "echo cmd; echo \"SERIAL_EXEC_RC=$?\"; echo SERIAL_EXEC_DONE_xyz\r\nline1\r\nSERIAL_EXEC_RC=7\r\nSERIAL_EXEC_DONE_xyz\r\n";
        let (stdout, exit_code) = parse_run_output(
            raw,
            "cmd; echo \"SERIAL_EXEC_RC=$?\"; echo SERIAL_EXEC_DONE_xyz",
            "SERIAL_EXEC_DONE_xyz",
        );

        assert_eq!(stdout, "line1");
        assert_eq!(exit_code, Some(7));
    }

    #[test]
    fn parse_output_strips_ansi_escapes() {
        let raw = "\x1b[1m\x1b[7m#\x1b[27m\x1b[1m\x1b[0m\x1b(B echo HELLO; echo \"SERIAL_EXEC_RC=$?\"; echo SERIAL_EXEC_DONE_abc\r\nHELLO\r\nSERIAL_EXEC_RC=0\r\nSERIAL_EXEC_DONE_abc\r\nroot@vault:~$ ";
        let (stdout, exit_code) = parse_run_output(
            raw,
            "echo HELLO; echo \"SERIAL_EXEC_RC=$?\"; echo SERIAL_EXEC_DONE_abc",
            "SERIAL_EXEC_DONE_abc",
        );

        assert_eq!(stdout, "HELLO");
        assert_eq!(exit_code, Some(0));
    }

    #[test]
    fn parse_output_multiline_result() {
        let raw = "echo cmd; echo \"SERIAL_EXEC_RC=$?\"; echo SERIAL_EXEC_DONE_m\r\nfoo\r\nbar\r\nbaz\r\nSERIAL_EXEC_RC=0\r\nSERIAL_EXEC_DONE_m\r\n$ ";
        let (stdout, exit_code) = parse_run_output(
            raw,
            "echo cmd; echo \"SERIAL_EXEC_RC=$?\"; echo SERIAL_EXEC_DONE_m",
            "SERIAL_EXEC_DONE_m",
        );

        assert_eq!(stdout, "foo\nbar\nbaz");
        assert_eq!(exit_code, Some(0));
    }

    #[test]
    fn parse_output_with_starship_prompt() {
        let raw = "12:39:50.822 vault ~\r\n\x1b[?2004h❯ c\x08cat /etc/os-release; echo \"SERIAL_EXEC_RC=$?\"; echo SERIAL_EXEC_DONE_abc123\x1b[?2004l\r\nline one\r\nline two\r\nSERIAL_EXEC_RC=0\r\nSERIAL_EXEC_DONE_abc123\r\nroot@vault:~$ ";
        let (stdout, exit_code) = parse_run_output(
            raw,
            "cat /etc/os-release; echo \"SERIAL_EXEC_RC=$?\"; echo SERIAL_EXEC_DONE_abc123",
            "SERIAL_EXEC_DONE_abc123",
        );

        assert_eq!(stdout, "line one\nline two");
        assert_eq!(exit_code, Some(0));
    }

    #[test]
    fn strip_ansi_removes_escape_sequences() {
        assert_eq!(strip_ansi("\x1b[1mhello\x1b[0m"), "hello");
        assert_eq!(strip_ansi("\x1b(Bplain"), "plain");
        assert_eq!(strip_ansi("no escapes here"), "no escapes here");
        assert_eq!(strip_ansi("\x1b[?2004htext\x1b[?2004l"), "text");
        assert_eq!(strip_ansi("a\x08b"), "ab");
    }
}
