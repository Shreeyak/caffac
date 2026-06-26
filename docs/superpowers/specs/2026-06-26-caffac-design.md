# caffac — Design Spec

**Date:** 2026-06-26  
**Status:** Approved

## Problem

Multiple parallel Claude Code sessions each want to prevent the Mac from sleeping while they're active. Raw `caffeinate` per session causes processes to pile up with no coordination. `caffac` solves this by running a single central `caffeinate -i` process managed by a background daemon, with all sessions pinging a shared timestamp file.

## Commands

| Command | Behaviour |
|---|---|
| `caffac ping` | Write current Unix timestamp to ping file. If daemon is not running, spawn it. If daemon is running but caffeinate is dead, restart caffeinate immediately. |
| `caffac stop` | Write `0` to ping file (marks expired). Kill caffeinate directly via PID file — no waiting for daemon poll cycle. |
| `caffac status` | Print daemon PID, caffeinate PID, seconds since last ping, and timeout remaining. |
| `caffac timeout` | Print current timeout in human-readable form (e.g. `2h`). |
| `caffac timeout <duration>` | Set timeout. Accepts `2h`, `90m`, `3600s`. Saves to config file. Takes effect on daemon's next poll. |
| `caffac --daemon` | Hidden subcommand. Runs the background poll loop. Not intended for direct use. |

## Architecture

Single Rust binary. The CLI and daemon are the same binary invoked with different subcommands.

### IPC: file-based

All coordination happens through files in `~/.local/share/caffac/`:

- `ping` — last ping as a Unix epoch float string (e.g. `1750123456.789`). Value `0` means stopped.
- `daemon.pid` — PID of the running daemon process.
- `caffeinate.pid` — PID of the managed `caffeinate` process.

The CLI writes; the daemon reads and writes. No sockets, no signals between CLI and daemon.

### Config

`~/.config/caffac/config.toml`:
```toml
timeout_secs = 7200
```

Created with defaults on first `caffac timeout <duration>` call. If absent, daemon uses 7200s default.

## Daemon Behaviour

1. Read `daemon.pid`. If the recorded process is alive, exit immediately (duplicate guard).
2. Write own PID to `daemon.pid`.
3. Spawn `caffeinate -i` as a detached child. Write its PID to `caffeinate.pid`.
4. Register `SIGTERM` handler: kill caffeinate, delete `daemon.pid` and `caffeinate.pid`, exit cleanly.
5. Poll every 30 seconds:
   - Read `ping` file. Parse as float; treat parse failure as `0`.
   - Compute `age = now - last_ping`.
   - If `age > timeout` and caffeinate alive → kill caffeinate, delete `caffeinate.pid`.
   - If `age <= timeout` and caffeinate dead → spawn caffeinate, write new PID.

## Source Layout

```
caffac/
  src/
    main.rs     — clap arg parsing, subcommand dispatch
    daemon.rs   — poll loop, caffeinate spawn/kill, SIGTERM handler
    state.rs    — state directory path constants, PID file read/write helpers, ping file read/write
    config.rs   — config.toml read/write, human duration parse/format
  Cargo.toml
```

## Dependencies

| Crate | Purpose |
|---|---|
| `clap` (derive feature) | Arg parsing |
| `nix` | `kill()`, `Pid`, `SIGTERM` |
| `humantime` | Parse `2h`/`90m`/`30s`; format durations for display |
| `serde` + `toml` | Config file serialisation |

## Installation

```bash
cargo build --release
cp target/release/caffac ~/.local/bin/caffac
```

Or `cargo install --path .` if `~/.cargo/bin` is on PATH.

## Claude Code Hook Wiring

```json
{
  "UserPromptSubmit": [{"hooks": [{"type": "command", "command": "caffac ping"}]}],
  "PreToolUse":       [{"hooks": [{"type": "command", "command": "caffac ping"}]}],
  "PostToolUse":      [{"hooks": [{"type": "command", "command": "caffac ping"}]}],
  "Stop":             [{"hooks": [{"type": "command", "command": "caffac stop"}]}],
  "SessionEnd":       [{"hooks": [{"type": "command", "command": "caffac stop"}]}]
}
```

`caffac` must be on the PATH used by Claude Code hooks, or the full path used.

## Out of Scope

- launchd / login persistence — daemon starts on first ping, dies on reboot
- Multi-user coordination — single user tool
- Windows / Linux — macOS only (`caffeinate` is macOS-specific)
