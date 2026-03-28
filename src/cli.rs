use clap::{Parser, Subcommand};
use humantime::parse_duration;
use std::path::PathBuf;
use std::time::Duration;

fn parse_timeout(raw: &str) -> Result<Duration, String> {
    parse_duration(raw).map_err(|error| error.to_string())
}

#[derive(Parser)]
#[command(name = "serial-exec", about = "OOB command execution over serial")]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,

    #[arg(long, global = true, default_value = "30s", value_parser = parse_timeout)]
    pub timeout: Duration,

    #[arg(long, global = true)]
    pub host_file: Option<PathBuf>,

    #[arg(long, global = true)]
    pub json: bool,
}

#[derive(Subcommand)]
pub enum Command {
    Run { host: String, command: String },
    Shell { host: String },
    Ping { host: String },
    List,
}
