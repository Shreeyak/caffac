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
