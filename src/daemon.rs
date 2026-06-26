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
        libc::signal(libc::SIGTERM, handle_sigterm as *const () as libc::sighandler_t);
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
