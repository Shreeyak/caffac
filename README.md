# caffac

Keeps your Mac awake while Claude Code sessions are active. A single `caffeinate -i` process is shared across all parallel sessions — no pile-up, no coordination overhead.

## How it works

A lightweight background daemon watches a shared ping file. Every Claude Code hook writes a timestamp to that file. If `now - last_ping > timeout`, the daemon kills `caffeinate`. The next ping restarts it. After 2 hours of no activity (no active sessions), the machine sleeps naturally.

```
Claude Code session A ──┐
Claude Code session B ──┼──▶  ~/.local/share/caffac/ping  ──▶  daemon  ──▶  caffeinate -i
Claude Code session C ──┘
```

## Commands

| Command | What it does |
|---|---|
| `caffac ping` | Update the activity timestamp. Starts the daemon (and caffeinate) on first call. |
| `caffac stop` | Force-stop caffeinate immediately. |
| `caffac status` | Show daemon PID, caffeinate PID, time since last ping, remaining keepalive. |
| `caffac timeout` | Show the current inactivity timeout. |
| `caffac timeout <duration>` | Set the timeout. Accepts `2h`, `90m`, `3600s`. Default: `2h`. |

## Install

```bash
git clone <this-repo> caffac
cd caffac
cargo install --path .
```

Requires Rust (`curl https://sh.rustup.rs | sh`). macOS only.

## Wire into Claude Code

Add to `~/.claude/settings.json`:

```json
"hooks": {
  "UserPromptSubmit": [{"hooks": [{"type": "command", "command": "caffac ping"}]}],
  "PreToolUse":       [{"hooks": [{"type": "command", "command": "caffac ping"}]}],
  "PostToolUse":      [{"hooks": [{"type": "command", "command": "caffac ping"}]}]
}
```

If `~/.cargo/bin` isn't on the PATH your hooks see, use the full path `/Users/yourname/.cargo/bin/caffac`.

## State files

| File | Contents |
|---|---|
| `~/.local/share/caffac/ping` | Last activity timestamp (Unix epoch float). `0` = stopped. |
| `~/.local/share/caffac/daemon.pid` | PID of the running daemon. |
| `~/.local/share/caffac/caffeinate.pid` | PID of the managed `caffeinate` process. |
| `~/.config/caffac/config.toml` | Timeout setting. Created on first `caffac timeout <duration>`. |
