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
