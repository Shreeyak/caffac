# caffeinate-manager — Handoff

## What this is

A macOS CLI tool that manages a single central `caffeinate` process on behalf of multiple callers (e.g. Claude Code hooks across parallel sessions).

## Problem it solves

- Raw `caffeinate -i -t <timeout> &` per hook call: processes pile up, no coordination
- Kill+restart approach: breaks with multiple parallel sessions (session A kills session B's caffeinate)
- cc-caffeine: Electron + npm overhead, uses `powerSaveBlocker` not native caffeinate

## Design

Two CLI commands:

- `caffeinate-manager ping` — called by hooks; tells the daemon "something is active, reset the expiry timer"
- `caffeinate-manager stop` — optional; force-uncaffeinate immediately (e.g. SessionEnd hook)

The daemon:
- Runs a single `caffeinate -i` process (no `-t`; daemon controls lifetime)
- Tracks a `last_ping` timestamp
- Polls every ~30s; if `now - last_ping > timeout`, kills caffeinate
- On next `ping` after expiry, restarts caffeinate automatically
- Starts lazily on first `ping` if not already running (no launchd, no reboot persistence needed)
- Lives for the session; reboots create a fresh daemon on next ping

## Decisions made

- **Language: Python** — glue code, ~50 lines, no build step, python3 built into macOS; Swift would be overkill for this
- **Timeout: configurable, default 2 hours**
- **Persistence: session-only** — no launchd plist; daemon spawns on first ping, dies when machine sleeps/reboots
- **IPC: file-based** — ping writes a timestamp to a lock file; daemon reads it on each poll cycle; simple, no sockets needed
- **Multiple sessions: handled naturally** — all sessions ping the same daemon; daemon holds one caffeinate process regardless of how many callers

## Claude Code hook wiring (planned)

```json
{
  "UserPromptSubmit": [{"type": "command", "command": "caffeinate-manager ping"}],
  "PreToolUse":       [{"type": "command", "command": "caffeinate-manager ping"}],
  "PostToolUse":      [{"type": "command", "command": "caffeinate-manager ping"}],
  "Stop":             [{"type": "command", "command": "caffeinate-manager stop"}],
  "SessionEnd":       [{"type": "command", "command": "caffeinate-manager stop"}]
}
```

## State files (planned locations)

- `~/.local/share/caffeinate-manager/ping` — last ping timestamp (epoch float)
- `~/.local/share/caffeinate-manager/daemon.pid` — daemon PID
- `~/.local/share/caffeinate-manager/caffeinate.pid` — caffeinate child PID

## Open questions before implementation

- Should `stop` kill the daemon too, or just caffeinate (leaving daemon running for next ping)?
- Should there be a `caffeinate-manager status` command for debugging?
- Config file location for timeout override — `~/.config/caffeinate-manager/config.json`?
- Should ping be a no-op if caffeinate is already running and timer is fresh (avoid file write on every tool use)?

## Next steps

1. Implement `daemon.py` — the background process managing caffeinate lifetime
2. Implement `cli.py` — thin wrapper: ping writes timestamp + ensures daemon is running, stop signals daemon
3. Wire into Claude Code settings.json hooks
4. Test with parallel Claude Code sessions
