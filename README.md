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

### Cross-compile Linux musl from macOS

For local Linux musl targets on macOS, install the target and LLVM tools and use the
`rust-lld` linker:

```bash
rustup target add aarch64-unknown-linux-musl x86_64-unknown-linux-musl
rustup component add llvm-tools

RUSTFLAGS='-C linker=rust-lld -C linker-flavor=ld.lld' \
  CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER=rust-lld \
  cargo build --release --target aarch64-unknown-linux-musl

RUSTFLAGS='-C linker=rust-lld -C linker-flavor=ld.lld' \
  CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER=rust-lld \
  cargo build --release --target x86_64-unknown-linux-musl
```

This is the same strategy used in the CI release workflow, which currently builds all targets with
`cargo` directly and avoids container-emulation issues.

## Release

GitHub Actions builds and publishes:
- `serial-exec-linux-arm64`
- `serial-exec-linux-amd64`
- `serial-exec-darwin-arm64`
