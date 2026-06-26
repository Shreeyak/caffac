# caffac Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build `caffac`, a Rust CLI that manages a single `caffeinate -i` process across multiple Claude Code sessions via file-based IPC.

**Architecture:** Single binary with five user-facing subcommands (`ping`, `stop`, `status`, `timeout`) plus a hidden `daemon` subcommand that runs the background poll loop. The CLI and daemon communicate through three files in `~/.local/share/caffac/`: a ping timestamp, a daemon PID, and a caffeinate PID.

**Tech Stack:** Rust 2021 edition, clap 4 (derive), nix 0.29, humantime 2, serde 1 + toml 0.8, libc 0.2.

## Global Constraints

- macOS only — `caffeinate` is a macOS binary
- State dir: `~/.local/share/caffac/`
- Config file: `~/.config/caffac/config.toml`
- Default timeout: 7200 seconds (2h)
- Daemon poll interval: 30 seconds
- Binary name: `caffac`
- All source in `src/` — four files: `main.rs`, `state.rs`, `config.rs`, `daemon.rs`

---

## File Map

| File | Responsibility |
|---|---|
| `Cargo.toml` | Package metadata and all dependencies |
| `src/state.rs` | State dir paths, PID file read/write, ping file read/write, process liveness check |
| `src/config.rs` | Config struct, `config.toml` read/write, `parse_duration`, `format_duration` |
| `src/daemon.rs` | `spawn_caffeinate`, `kill_caffeinate`, `run_daemon` (poll loop + SIGTERM handler) |
| `src/main.rs` | clap CLI definition, subcommand dispatch, `cmd_ping/stop/status/timeout` |

---

### Task 1: Project scaffold

**Files:**
- Create: `Cargo.toml`
- Create: `src/main.rs` (stub)

**Interfaces:**
- Produces: compiling Rust project with all dependencies available

- [ ] **Step 1: Initialise the Rust project**

Run from `/Users/shrek/work/claude-plugins/caffeinate-manager`:
```bash
cargo init --name caffac
```
Expected: creates `src/main.rs` with `fn main() {}` and a basic `Cargo.toml`.

- [ ] **Step 2: Replace `Cargo.toml` with full dependency set**

```toml
[package]
name = "caffac"
version = "0.1.0"
edition = "2021"

[[bin]]
name = "caffac"
path = "src/main.rs"

[dependencies]
clap = { version = "4", features = ["derive"] }
nix = { version = "0.29", features = ["signal", "process"] }
humantime = "2"
serde = { version = "1", features = ["derive"] }
toml = "0.8"
libc = "0.2"

[dev-dependencies]
tempfile = "3"
```

- [ ] **Step 3: Verify it compiles**

```bash
cargo build
```
Expected: compiles cleanly, no errors.

- [ ] **Step 4: Commit**

```bash
git add Cargo.toml Cargo.lock src/main.rs
git commit -m "feat: scaffold caffac Rust project"
```

---

### Task 2: `src/state.rs` — file paths and IPC helpers

**Files:**
- Create: `src/state.rs`
- Modify: `src/main.rs` — add `mod state;`

**Interfaces:**
- Consumes: nothing
- Produces:
  - `state_dir() -> PathBuf`
  - `ping_file() -> PathBuf`
  - `daemon_pid_file() -> PathBuf`
  - `caffeinate_pid_file() -> PathBuf`
  - `ensure_state_dir()`
  - `process_alive(pid: u32) -> bool`
  - `read_pid(path: &PathBuf) -> Option<u32>`
  - `write_pid(path: &PathBuf, pid: u32)`
  - `read_ping() -> f64`
  - `write_ping(value: f64)`
  - `now_secs() -> f64`
  - `remove_file_if_exists(path: &PathBuf)`

- [ ] **Step 1: Write the failing tests**

Create `src/state.rs` with only the test module:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    #[test]
    fn test_process_alive_self() {
        assert!(process_alive(std::process::id()));
    }

    #[test]
    fn test_process_alive_invalid() {
        // PID 99999999 almost certainly does not exist
        assert!(!process_alive(99999999));
    }

    #[test]
    fn test_write_read_pid_round_trip() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("test.pid");
        write_pid(&path, std::process::id());
        assert_eq!(read_pid(&path), Some(std::process::id()));
    }

    #[test]
    fn test_read_pid_dead_process() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("test.pid");
        fs::write(&path, "99999999").unwrap();
        assert_eq!(read_pid(&path), None);
    }

    #[test]
    fn test_write_read_ping_round_trip() {
        let dir = TempDir::new().unwrap();
        // Override state_dir is not straightforward; test the raw file ops instead
        let path = dir.path().join("ping");
        fs::write(&path, "1234567890.5").unwrap();
        let v: f64 = fs::read_to_string(&path).unwrap().trim().parse().unwrap();
        assert!((v - 1234567890.5).abs() < 0.001);
    }

    #[test]
    fn test_now_secs_is_recent() {
        let now = now_secs();
        // 2026-01-01 in epoch is ~1767225600; we should be well above that
        assert!(now > 1_700_000_000.0);
    }
}
```

- [ ] **Step 2: Run to confirm they fail**

```bash
cargo test
```
Expected: compile error — `process_alive`, `write_pid`, etc. not defined.

- [ ] **Step 3: Implement `src/state.rs`**

Replace the file with the full implementation:

```rust
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

pub fn state_dir() -> PathBuf {
    let home = std::env::var("HOME").expect("HOME not set");
    PathBuf::from(home).join(".local/share/caffac")
}

pub fn ping_file() -> PathBuf {
    state_dir().join("ping")
}

pub fn daemon_pid_file() -> PathBuf {
    state_dir().join("daemon.pid")
}

pub fn caffeinate_pid_file() -> PathBuf {
    state_dir().join("caffeinate.pid")
}

pub fn ensure_state_dir() {
    fs::create_dir_all(state_dir()).expect("failed to create state dir");
}

pub fn process_alive(pid: u32) -> bool {
    use nix::sys::signal::kill;
    use nix::unistd::Pid;
    kill(Pid::from_raw(pid as i32), None).is_ok()
}

pub fn read_pid(path: &PathBuf) -> Option<u32> {
    let s = fs::read_to_string(path).ok()?;
    let pid: u32 = s.trim().parse().ok()?;
    if process_alive(pid) { Some(pid) } else { None }
}

pub fn write_pid(path: &PathBuf, pid: u32) {
    fs::write(path, pid.to_string()).expect("failed to write pid file");
}

pub fn read_ping() -> f64 {
    fs::read_to_string(ping_file())
        .ok()
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(0.0)
}

pub fn write_ping(value: f64) {
    ensure_state_dir();
    fs::write(ping_file(), value.to_string()).expect("failed to write ping file");
}

pub fn now_secs() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs_f64()
}

pub fn remove_file_if_exists(path: &PathBuf) {
    let _ = fs::remove_file(path);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    #[test]
    fn test_process_alive_self() {
        assert!(process_alive(std::process::id()));
    }

    #[test]
    fn test_process_alive_invalid() {
        assert!(!process_alive(99999999));
    }

    #[test]
    fn test_write_read_pid_round_trip() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("test.pid");
        write_pid(&path, std::process::id());
        assert_eq!(read_pid(&path), Some(std::process::id()));
    }

    #[test]
    fn test_read_pid_dead_process() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("test.pid");
        fs::write(&path, "99999999").unwrap();
        assert_eq!(read_pid(&path), None);
    }

    #[test]
    fn test_now_secs_is_recent() {
        let now = now_secs();
        assert!(now > 1_700_000_000.0);
    }
}
```

- [ ] **Step 4: Add `mod state;` to `src/main.rs`**

Replace `src/main.rs` with:
```rust
mod state;

fn main() {}
```

- [ ] **Step 5: Run tests to confirm they pass**

```bash
cargo test state
```
Expected: 5 tests pass.

- [ ] **Step 6: Commit**

```bash
git add src/state.rs src/main.rs
git commit -m "feat: add state.rs — file paths and IPC helpers"
```

---

### Task 3: `src/config.rs` — config file and duration parsing

**Files:**
- Create: `src/config.rs`
- Modify: `src/main.rs` — add `mod config;`

**Interfaces:**
- Consumes: nothing
- Produces:
  - `Config { timeout_secs: u64 }` — implements `Default` (7200)
  - `read_config() -> Config`
  - `write_config(config: &Config)`
  - `parse_duration(s: &str) -> Result<u64, String>`
  - `format_duration(secs: u64) -> String`

- [ ] **Step 1: Write the failing tests**

Create `src/config.rs` with only the test module:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;
    use std::env;

    #[test]
    fn test_parse_duration_hours() {
        assert_eq!(parse_duration("2h").unwrap(), 7200);
    }

    #[test]
    fn test_parse_duration_minutes() {
        assert_eq!(parse_duration("90m").unwrap(), 5400);
    }

    #[test]
    fn test_parse_duration_seconds() {
        assert_eq!(parse_duration("30s").unwrap(), 30);
    }

    #[test]
    fn test_parse_duration_invalid() {
        assert!(parse_duration("abc").is_err());
    }

    #[test]
    fn test_format_duration_hours_only() {
        assert_eq!(format_duration(7200), "2h");
    }

    #[test]
    fn test_format_duration_hours_and_minutes() {
        assert_eq!(format_duration(5400), "1h 30m");
    }

    #[test]
    fn test_format_duration_minutes_only() {
        assert_eq!(format_duration(300), "5m");
    }

    #[test]
    fn test_format_duration_seconds_only() {
        assert_eq!(format_duration(45), "45s");
    }

    #[test]
    fn test_format_duration_zero() {
        assert_eq!(format_duration(0), "0s");
    }

    #[test]
    fn test_config_default() {
        let c = Config::default();
        assert_eq!(c.timeout_secs, 7200);
    }

    #[test]
    fn test_write_read_config_round_trip() {
        let dir = TempDir::new().unwrap();
        // Point HOME at tempdir so config_path() resolves there
        env::set_var("HOME", dir.path());
        let cfg = Config { timeout_secs: 3600 };
        write_config(&cfg);
        let loaded = read_config();
        assert_eq!(loaded.timeout_secs, 3600);
    }
}
```

- [ ] **Step 2: Run to confirm they fail**

```bash
cargo test config
```
Expected: compile error — types not defined yet.

- [ ] **Step 3: Implement `src/config.rs`**

```rust
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

const DEFAULT_TIMEOUT_SECS: u64 = 7200;

#[derive(Serialize, Deserialize)]
pub struct Config {
    pub timeout_secs: u64,
}

impl Default for Config {
    fn default() -> Self {
        Config { timeout_secs: DEFAULT_TIMEOUT_SECS }
    }
}

pub fn config_path() -> PathBuf {
    let home = std::env::var("HOME").expect("HOME not set");
    PathBuf::from(home).join(".config/caffac/config.toml")
}

pub fn read_config() -> Config {
    fs::read_to_string(config_path())
        .ok()
        .and_then(|s| toml::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn write_config(config: &Config) {
    let path = config_path();
    fs::create_dir_all(path.parent().unwrap()).expect("failed to create config dir");
    let content = toml::to_string(config).expect("failed to serialise config");
    fs::write(&path, content).expect("failed to write config file");
}

pub fn parse_duration(s: &str) -> Result<u64, String> {
    humantime::parse_duration(s)
        .map(|d| d.as_secs())
        .map_err(|e| format!("invalid duration '{}': {}", s, e))
}

pub fn format_duration(secs: u64) -> String {
    if secs == 0 {
        return "0s".to_string();
    }
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    let mut parts = Vec::new();
    if h > 0 { parts.push(format!("{}h", h)); }
    if m > 0 { parts.push(format!("{}m", m)); }
    if s > 0 { parts.push(format!("{}s", s)); }
    parts.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::env;
    use tempfile::TempDir;

    #[test]
    fn test_parse_duration_hours() {
        assert_eq!(parse_duration("2h").unwrap(), 7200);
    }

    #[test]
    fn test_parse_duration_minutes() {
        assert_eq!(parse_duration("90m").unwrap(), 5400);
    }

    #[test]
    fn test_parse_duration_seconds() {
        assert_eq!(parse_duration("30s").unwrap(), 30);
    }

    #[test]
    fn test_parse_duration_invalid() {
        assert!(parse_duration("abc").is_err());
    }

    #[test]
    fn test_format_duration_hours_only() {
        assert_eq!(format_duration(7200), "2h");
    }

    #[test]
    fn test_format_duration_hours_and_minutes() {
        assert_eq!(format_duration(5400), "1h 30m");
    }

    #[test]
    fn test_format_duration_minutes_only() {
        assert_eq!(format_duration(300), "5m");
    }

    #[test]
    fn test_format_duration_seconds_only() {
        assert_eq!(format_duration(45), "45s");
    }

    #[test]
    fn test_format_duration_zero() {
        assert_eq!(format_duration(0), "0s");
    }

    #[test]
    fn test_config_default() {
        let c = Config::default();
        assert_eq!(c.timeout_secs, 7200);
    }

    #[test]
    fn test_write_read_config_round_trip() {
        let dir = TempDir::new().unwrap();
        env::set_var("HOME", dir.path());
        let cfg = Config { timeout_secs: 3600 };
        write_config(&cfg);
        let loaded = read_config();
        assert_eq!(loaded.timeout_secs, 3600);
    }
}
```

- [ ] **Step 4: Add `mod config;` to `src/main.rs`**

```rust
mod config;
mod state;

fn main() {}
```

- [ ] **Step 5: Run tests to confirm they pass**

```bash
cargo test config
```
Expected: 11 tests pass.

- [ ] **Step 6: Commit**

```bash
git add src/config.rs src/main.rs
git commit -m "feat: add config.rs — config file and duration parsing"
```

---

### Task 4: `src/daemon.rs` — caffeinate lifecycle and poll loop

**Files:**
- Create: `src/daemon.rs`
- Modify: `src/main.rs` — add `mod daemon;`

**Interfaces:**
- Consumes:
  - `state::{caffeinate_pid_file, daemon_pid_file, now_secs, ping_file (via read_ping), process_alive, read_pid, read_ping, remove_file_if_exists, write_pid}`
  - `config::read_config`
- Produces:
  - `spawn_caffeinate() -> u32`
  - `kill_caffeinate()`
  - `run_daemon()`

No unit tests for the daemon — its behaviour (spawning processes, sleeping, signal handling) is verified manually in Task 5's smoke test.

- [ ] **Step 1: Create `src/daemon.rs`**

```rust
use crate::config::read_config;
use crate::state::{
    caffeinate_pid_file, daemon_pid_file, now_secs, read_pid, read_ping,
    remove_file_if_exists, write_pid,
};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

static SHUTDOWN: AtomicBool = AtomicBool::new(false);

extern "C" fn handle_sigterm(_: libc::c_int) {
    SHUTDOWN.store(true, Ordering::Relaxed);
}

pub fn spawn_caffeinate() -> u32 {
    let child = Command::new("caffeinate")
        .arg("-i")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("failed to spawn caffeinate");
    let pid = child.id();
    std::mem::forget(child); // detach — caffeinate runs until we kill it
    write_pid(&caffeinate_pid_file(), pid);
    pid
}

pub fn kill_caffeinate() {
    use nix::sys::signal::{kill, Signal};
    use nix::unistd::Pid;
    if let Some(pid) = read_pid(&caffeinate_pid_file()) {
        let _ = kill(Pid::from_raw(pid as i32), Some(Signal::SIGTERM));
    }
    remove_file_if_exists(&caffeinate_pid_file());
}

pub fn run_daemon() {
    // Duplicate guard — exit silently if another daemon is alive
    if read_pid(&daemon_pid_file()).is_some() {
        return;
    }

    write_pid(&daemon_pid_file(), std::process::id());

    unsafe {
        libc::signal(libc::SIGTERM, handle_sigterm as libc::sighandler_t);
    }

    spawn_caffeinate();

    loop {
        thread::sleep(Duration::from_secs(30));

        if SHUTDOWN.load(Ordering::Relaxed) {
            kill_caffeinate();
            remove_file_if_exists(&daemon_pid_file());
            return;
        }

        let last_ping = read_ping();
        let now = now_secs();
        let timeout = read_config().timeout_secs as f64;
        let is_active = last_ping > 0.0 && (now - last_ping) <= timeout;
        let caffeinate_alive = read_pid(&caffeinate_pid_file()).is_some();

        if is_active && !caffeinate_alive {
            spawn_caffeinate();
        } else if !is_active && caffeinate_alive {
            kill_caffeinate();
        }
    }
}
```

- [ ] **Step 2: Add `mod daemon;` to `src/main.rs`**

```rust
mod config;
mod daemon;
mod state;

fn main() {}
```

- [ ] **Step 3: Verify it compiles**

```bash
cargo build
```
Expected: no errors.

- [ ] **Step 4: Commit**

```bash
git add src/daemon.rs src/main.rs
git commit -m "feat: add daemon.rs — caffeinate lifecycle and poll loop"
```

---

### Task 5: `src/main.rs` — CLI and smoke test

**Files:**
- Modify: `src/main.rs` — full CLI implementation

**Interfaces:**
- Consumes:
  - `config::{format_duration, parse_duration, read_config, write_config, Config}`
  - `daemon::{kill_caffeinate, run_daemon, spawn_caffeinate}`
  - `state::{caffeinate_pid_file, daemon_pid_file, ensure_state_dir, now_secs, read_pid, read_ping, write_ping}`

- [ ] **Step 1: Replace `src/main.rs` with the full CLI**

```rust
mod config;
mod daemon;
mod state;

use clap::{Parser, Subcommand};
use config::{format_duration, parse_duration, read_config, write_config, Config};
use daemon::{kill_caffeinate, run_daemon, spawn_caffeinate};
use state::{
    caffeinate_pid_file, daemon_pid_file, ensure_state_dir, now_secs,
    read_pid, read_ping, write_ping,
};
use std::process::{Command, Stdio};

#[derive(Parser)]
#[command(name = "caffac", about = "Prevent Mac sleep across Claude Code sessions")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Write ping timestamp; start daemon if needed
    Ping,
    /// Kill caffeinate and clear the ping timer
    Stop,
    /// Show daemon, caffeinate, and timer status
    Status,
    /// Show or set the inactivity timeout
    Timeout {
        /// Duration to set (e.g. 2h, 90m, 3600s). Omit to show current value.
        duration: Option<String>,
    },
    #[command(hide = true)]
    Daemon,
}

fn main() {
    let cli = Cli::parse();
    match cli.command {
        Commands::Ping => cmd_ping(),
        Commands::Stop => cmd_stop(),
        Commands::Status => cmd_status(),
        Commands::Timeout { duration } => cmd_timeout(duration),
        Commands::Daemon => run_daemon(),
    }
}

fn cmd_ping() {
    ensure_state_dir();
    write_ping(now_secs());

    if read_pid(&daemon_pid_file()).is_none() {
        let exe = std::env::current_exe().expect("can't find own path");
        Command::new(exe)
            .arg("daemon")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("failed to spawn daemon");
    } else if read_pid(&caffeinate_pid_file()).is_none() {
        spawn_caffeinate();
    }
}

fn cmd_stop() {
    write_ping(0.0);
    kill_caffeinate();
}

fn cmd_status() {
    let daemon_pid = read_pid(&daemon_pid_file());
    let caffeinate_pid = read_pid(&caffeinate_pid_file());
    let last_ping = read_ping();
    let config = read_config();

    println!(
        "Daemon:     {}",
        daemon_pid
            .map(|p| format!("running (pid {})", p))
            .unwrap_or_else(|| "not running".to_string())
    );
    println!(
        "Caffeinate: {}",
        caffeinate_pid
            .map(|p| format!("running (pid {})", p))
            .unwrap_or_else(|| "not running".to_string())
    );

    if last_ping == 0.0 {
        println!("Last ping:  stopped");
    } else {
        let age = now_secs() - last_ping;
        let remaining = (config.timeout_secs as f64 - age).max(0.0) as u64;
        println!(
            "Last ping:  {}s ago  ({} remaining)",
            age as u64,
            format_duration(remaining)
        );
    }
    println!("Timeout:    {}", format_duration(config.timeout_secs));
}

fn cmd_timeout(duration: Option<String>) {
    match duration {
        None => println!("{}", format_duration(read_config().timeout_secs)),
        Some(s) => match parse_duration(&s) {
            Ok(secs) => {
                write_config(&Config { timeout_secs: secs });
                println!("Timeout set to {}", format_duration(secs));
            }
            Err(e) => {
                eprintln!("error: {}", e);
                std::process::exit(1);
            }
        },
    }
}
```

- [ ] **Step 2: Build release binary**

```bash
cargo build --release
```
Expected: `target/release/caffac` exists.

- [ ] **Step 3: Smoke test — ping**

```bash
./target/release/caffac ping
sleep 1
./target/release/caffac status
```
Expected output (PIDs will differ):
```
Daemon:     running (pid 12345)
Caffeinate: running (pid 12346)
Last ping:  1s ago  (1h 59m 59s remaining)
Timeout:    2h
```

- [ ] **Step 4: Smoke test — stop then ping restarts immediately**

```bash
./target/release/caffac stop
./target/release/caffac status
```
Expected:
```
Daemon:     running (pid 12345)
Caffeinate: not running
Last ping:  stopped
Timeout:    2h
```

```bash
./target/release/caffac ping
./target/release/caffac status
```
Expected: Caffeinate shows running again.

- [ ] **Step 5: Smoke test — timeout command**

```bash
./target/release/caffac timeout
```
Expected: `2h`

```bash
./target/release/caffac timeout 90m
./target/release/caffac timeout
```
Expected: `1h 30m`

Reset: `./target/release/caffac timeout 2h`

- [ ] **Step 6: Install the binary**

```bash
cargo install --path .
```
Expected: `~/.cargo/bin/caffac` exists and `caffac status` works from any directory.

- [ ] **Step 7: Run all tests**

```bash
cargo test
```
Expected: all tests pass.

- [ ] **Step 8: Commit**

```bash
git add src/main.rs
git commit -m "feat: add main.rs — CLI commands and dispatch"
```

---

### Task 6: Wire Claude Code hooks

**Files:**
- Modify: `~/.claude/settings.json` — add hook entries

**Interfaces:**
- Consumes: `caffac` binary on PATH (via `~/.cargo/bin/caffac`)

- [ ] **Step 1: Confirm caffac is on the PATH Claude Code hooks use**

```bash
which caffac
```
Expected: `/Users/shrek/.cargo/bin/caffac`

If `~/.cargo/bin` is not on the PATH that hooks see, use the full path in the hook commands below.

- [ ] **Step 2: Update `~/.claude/settings.json` hooks section**

Add/replace the following keys inside the `"hooks"` object. Preserve all existing hook entries (e.g. the `SendUserFile` PostToolUse hook):

```json
"UserPromptSubmit": [
  {
    "hooks": [{"type": "command", "command": "caffac ping"}]
  }
],
"PreToolUse": [
  {
    "hooks": [{"type": "command", "command": "caffac ping"}]
  }
],
"PostToolUse": [
  {
    "matcher": "SendUserFile",
    "hooks": [
      {"type": "command", "command": "/Users/shrek/.claude/hooks/open-sent-files.sh"}
    ]
  },
  {
    "hooks": [{"type": "command", "command": "caffac ping"}]
  }
],
"Stop": [
  {
    "hooks": [{"type": "command", "command": "caffac stop"}]
  }
],
"SessionEnd": [
  {
    "hooks": [{"type": "command", "command": "caffac stop"}]
  }
]
```

- [ ] **Step 3: Verify hooks fire — run `caffac stop` to reset, then open a new Claude Code session and check status**

```bash
caffac stop
# open a new Claude Code session, submit any prompt, then:
caffac status
```
Expected: Daemon and Caffeinate both show running.

- [ ] **Step 4: Final commit**

```bash
git add docs/
git commit -m "feat: complete caffac — wire hooks and final plan"
```
