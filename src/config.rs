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
