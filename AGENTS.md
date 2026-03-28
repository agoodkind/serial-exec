# serial-exec AGENTS

This document keeps agent-facing project context aligned with build behavior and release output so
future edits stay drift-resistant.

## Canonical command sources

- `Cargo aliases` are defined in `.cargo/config.toml`.
- `Release workflow` matrix and linker settings live in `.github/workflows/release.yml`.
- `End-user build instructions` live in this file and `README.md`.

## Build and validation baseline

Use the following baseline checks when touching command or transport behavior:

- `cargo build-native`
- `cargo test-all`
- `cargo clippy-warn`
- `cargo fmt-check`
- `cargo build-aarch64-linux-musl`
- `cargo build-x86_64-linux-musl`

When Linux musl builds are required, set:

```bash
RUSTFLAGS='-C linker=rust-lld -C linker-flavor=ld.lld'
```

with the matching target linker variable for each target:

- `CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER=rust-lld`
- `CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER=rust-lld`

## Drift-proof maintenance

- If release targets, artifact names, or linker strategy change, update `AGENTS.md`, `README.md`,
  and `.github/workflows/release.yml` together before merging.
- When behavior changes in command semantics, prioritize updating README usage examples and then keep
  agent context aligned in this file.

## Current release matrix (single source for this section)

- `aarch64-unknown-linux-musl` → `serial-exec-linux-arm64`
- `x86_64-unknown-linux-musl` → `serial-exec-linux-amd64`
- `aarch64-apple-darwin` → `serial-exec-darwin-arm64`
