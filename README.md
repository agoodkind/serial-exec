# serial-exec

`serial-exec` is an OOB utility for command execution over a serial console.

It is written in Rust and designed for workflows like accessing `vault` and other
machines through serial from a host where SSH is unavailable.

## Requirements

- Rust 1.75+
- A serial port such as `/dev/ttyUSB0`

## Install

```bash
curl -fsSL https://raw.githubusercontent.com/agoodkind/serial-exec/main/install.sh | sh
```

If the release asset does not match your platform, run:

```bash
cargo install --git https://github.com/agoodkind/serial-exec --locked --bin serial-exec
```

## Configuration

`serial-exec` reads host definitions from TOML in this order:

1. `--host-file`
2. `SERIAL_EXEC_CONFIG` environment variable
3. `~/.config/serial-exec/hosts.toml`

Example config:

```toml
[hosts.vault]
device = "/dev/ttyUSB0"
baud = 115200
prompt = '(?m)[#$] $'
user = "root"
```

## Usage

```bash
serial-exec list
serial-exec ping vault
serial-exec run vault "qm list"
serial-exec run vault "qm list" --json
serial-exec shell vault
```

Global flags:

- `--timeout 30s`
- `--host-file <path>`
- `--json`

`Ctrl-]` exits shell mode.

## Development

```bash
cargo build
cargo test
cargo clippy
cargo fmt --check
```

## Release

GitHub Actions builds and publishes:
- `serial-exec-linux-arm64`
- `serial-exec-linux-amd64`
- `serial-exec-darwin-arm64`
