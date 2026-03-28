mod cli;
mod config;
mod error;
mod run;
mod serial;
mod shell;
mod transport;

#[cfg(unix)]
mod unix;

use crate::cli::{Cli, Command};
use crate::config::{HostConfig, load_config};
use crate::error::SerialExecError;
use crate::run::{ping, run_command};
use crate::serial::SerialConn;
use crate::shell::run_shell;
use crate::transport::Transport;
#[cfg(unix)]
use crate::unix::UnixConn;
use anyhow::Context;
use clap::Parser;
use serde::Serialize;
use std::process;
use std::sync::{Arc, Mutex};

#[derive(Serialize)]
struct RunOutput {
    host: String,
    command: String,
    stdout: String,
    exit_code: Option<i32>,
    elapsed_ms: u128,
    device: String,
}

#[derive(Serialize)]
struct PingOutput {
    host: String,
    ok: bool,
    device: String,
}

#[derive(Serialize)]
struct HostSummary {
    name: String,
    device: String,
    baud: u32,
    user: Option<String>,
    prompt: Option<String>,
}

#[derive(Serialize)]
struct ListOutput {
    hosts: Vec<HostSummary>,
}

fn open_transport(host_config: &HostConfig) -> Result<Box<dyn Transport + Send>, SerialExecError> {
    #[cfg(unix)]
    {
        if host_config.is_unix_socket() {
            let path = host_config.socket_path();
            return Ok(Box::new(UnixConn::open(path)?));
        }
    }
    Ok(Box::new(SerialConn::open(host_config)?))
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let config = load_config(cli.host_file.as_deref())?;

    match cli.command {
        Command::Run { host, command } => {
            let host_config = config
                .get_host(&host)
                .ok_or_else(|| SerialExecError::HostNotFound(host.clone()))?;

            let mut conn = open_transport(host_config).context("failed to open transport")?;
            let result = run_command(&mut *conn, host_config, &command, cli.timeout)
                .context("failed to run command")?;

            if cli.json {
                let payload = RunOutput {
                    host,
                    command,
                    stdout: result.stdout,
                    exit_code: result.exit_code,
                    elapsed_ms: result.elapsed.as_millis(),
                    device: result.device,
                };
                println!("{}", serde_json::to_string_pretty(&payload)?);
            } else {
                println!("{}", result.stdout);
            }

            let exit_code = result.exit_code.unwrap_or(0);
            if exit_code != 0 {
                process::exit(exit_code);
            }
        }
        Command::Shell { host } => {
            let host_config = config
                .get_host(&host)
                .ok_or_else(|| SerialExecError::HostNotFound(host.clone()))?;
            let conn = open_transport(host_config).context("failed to open transport")?;
            run_shell(Arc::new(Mutex::new(conn)))?;
        }
        Command::Ping { host } => {
            let host_config = config
                .get_host(&host)
                .ok_or_else(|| SerialExecError::HostNotFound(host.clone()))?;
            let mut conn = open_transport(host_config).context("failed to open transport")?;

            let status = ping(&mut *conn, cli.timeout).is_ok();

            if cli.json {
                let payload = PingOutput {
                    host: host.clone(),
                    ok: status,
                    device: host_config.device.clone(),
                };
                println!("{}", serde_json::to_string_pretty(&payload)?);
            } else if status {
                println!("{}: responsive", host);
            } else {
                println!("{}: no response", host);
            }

            if !status {
                process::exit(1);
            }
        }
        Command::List => {
            let mut hosts = config
                .hosts
                .iter()
                .map(|(name, host)| HostSummary {
                    name: name.to_string(),
                    device: host.device.clone(),
                    baud: host.baud,
                    user: host.user.clone(),
                    prompt: host.prompt.clone(),
                })
                .collect::<Vec<_>>();
            hosts.sort_by(|a, b| a.name.cmp(&b.name));

            if cli.json {
                let payload = ListOutput { hosts };
                println!("{}", serde_json::to_string_pretty(&payload)?);
            } else {
                print_host_table(&hosts);
            }
        }
    }

    Ok(())
}

fn print_host_table(hosts: &[HostSummary]) {
    if hosts.is_empty() {
        println!("No hosts configured");
        return;
    }

    println!(
        "{:<16} {:<18} {:<8} {:<12} PROMPT",
        "NAME", "DEVICE", "BAUD", "USER"
    );
    println!("{:->16} {:->18} {:->8} {:->12} {:->28}", "", "", "", "", "");
    for host in hosts {
        println!(
            "{:<16} {:<18} {:<8} {:<12} {}",
            host.name,
            host.device,
            host.baud,
            host.user.as_deref().unwrap_or("-"),
            host.prompt.as_deref().unwrap_or("-"),
        );
    }
}
