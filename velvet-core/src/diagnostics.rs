//! A local error log, and the bug report link that carries its recent lines.
//!
//! Velvet sends nothing anywhere on its own (see the privacy policy): errors
//! the user would otherwise never see, such as a crash or a save that
//! failed, are appended to `velvet.log` in the platform data folder. **Report
//! a bug** opens a GitHub issue form filled in with the version, the system
//! and the last lines of that log, which the user reads and edits before
//! submitting anything.

use once_cell::sync::Lazy;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

/// Where new issues are filed: the bug report issue form.
pub const ISSUES_URL: &str = "https://github.com/serbanbjd/velvet/issues/new";
const LOG_FILE: &str = "velvet.log";
/// When the log passes this size it becomes `velvet.log.1` (replacing the
/// one before) and a new log starts, so it never grows past twice this.
const MAX_LOG_BYTES: u64 = 512 * 1024;
/// Longest line kept in the log; a longer message is cut.
const MAX_LINE_CHARS: usize = 2000;
/// How many recent lines a bug report carries, and how long each may be,
/// so the issue URL stays well under browsers' and GitHub's limits.
const REPORT_LINES: usize = 15;
const REPORT_LINE_CHARS: usize = 300;

struct Log {
    dir: Option<PathBuf>,
    /// The last message written, so one failing every few seconds (a save,
    /// a folder sync) is logged once rather than filling the log.
    last: Option<String>,
}

static LOG: Lazy<Mutex<Log>> = Lazy::new(|| {
    Mutex::new(Log {
        // Unit tests never write to the real log.
        dir: if cfg!(test) { None } else { default_log_dir() },
        last: None,
    })
});

fn lock() -> std::sync::MutexGuard<'static, Log> {
    LOG.lock().unwrap_or_else(|e| e.into_inner())
}

/// The platform data folder's `logs` folder. It stays there when the user
/// moves Velvet's data (which may be a synced or shared folder).
fn default_log_dir() -> Option<PathBuf> {
    crate::persistence::default_data_dir().map(|dir| dir.join("logs"))
}

/// The folder the log is in.
pub fn log_dir() -> Option<PathBuf> {
    lock().dir.clone()
}

/// Appends `what: detail` to the log with the time, unless it is the same
/// as the last message. Never fails: a log that can't be written is skipped.
pub fn record(what: &str, detail: &str) {
    write_line(&mut lock(), what, detail);
}

fn write_line(log: &mut Log, what: &str, detail: &str) {
    let message = one_line(&format!("{what}: {detail}"), MAX_LINE_CHARS);
    if log.last.as_deref() == Some(message.as_str()) {
        return;
    }
    let Some(dir) = log.dir.clone() else {
        return;
    };
    if append(&dir, &format!("{} {message}\n", utc_now())).is_ok() {
        log.last = Some(message);
    }
}

fn append(dir: &Path, line: &str) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let path = dir.join(LOG_FILE);
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > MAX_LOG_BYTES) {
        std::fs::rename(&path, dir.join(format!("{LOG_FILE}.1")))?;
    }
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?
        .write_all(line.as_bytes())
}

/// The last `n` lines of the log, oldest first.
pub fn recent(n: usize) -> Vec<String> {
    log_dir().map(|dir| recent_in(&dir, n)).unwrap_or_default()
}

fn recent_in(dir: &Path, n: usize) -> Vec<String> {
    let text = std::fs::read_to_string(dir.join(LOG_FILE)).unwrap_or_default();
    let lines: Vec<String> = text.lines().map(str::to_string).collect();
    lines[lines.len().saturating_sub(n)..].to_vec()
}

/// Logs every panic (with where it happened) before the default handler
/// runs, so a crash leaves a line in the log.
pub fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let message = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "(no message)".into());
        let place = info
            .location()
            .map(|l| format!(" at {}:{}", l.file(), l.line()))
            .unwrap_or_default();
        let thread = std::thread::current();
        let thread = thread.name().unwrap_or("unnamed");
        record("Crash", &format!("{message}{place} (thread {thread})"));
        previous(info);
    }));
}

/// What goes in the issue form's fields.
pub struct BugReport<'a> {
    pub version: &'a str,
    /// One of the form's options: "macOS", "Windows" or "Linux".
    pub os: &'a str,
    /// One of the form's "Where did you install it from?" options, if known.
    pub source: Option<&'a str>,
    /// Recent log lines, oldest first.
    pub recent_errors: &'a [String],
}

/// The issue form's operating system option for this build.
pub fn os_name() -> &'static str {
    if cfg!(target_os = "macos") {
        "macOS"
    } else if cfg!(target_os = "windows") {
        "Windows"
    } else {
        "Linux"
    }
}

/// A new-issue link with the bug report form filled in. The user sees all
/// of it on GitHub, and can edit or remove it, before anything is posted.
pub fn bug_report_url(report: &BugReport) -> String {
    let mut params: Vec<(&str, String)> = vec![
        ("template", "bug_report.yml".into()),
        ("labels", "bug".into()),
        ("version", report.version.into()),
        ("os", report.os.into()),
    ];
    if let Some(source) = report.source {
        params.push(("source", source.into()));
    }
    let errors: Vec<String> = report.recent_errors
        [report.recent_errors.len().saturating_sub(REPORT_LINES)..]
        .iter()
        .map(|line| tidy_paths(&one_line(line, REPORT_LINE_CHARS)))
        .collect();
    if !errors.is_empty() {
        params.push((
            "extra",
            format!(
                "Recent errors from Velvet's log (check them for anything private before submitting):\n```\n{}\n```",
                errors.join("\n")
            ),
        ));
    }
    reqwest::Url::parse_with_params(ISSUES_URL, &params)
        .map(String::from)
        .unwrap_or_else(|_| ISSUES_URL.to_string())
}

/// `text` on one line, cut to `max` characters.
fn one_line(text: &str, max: usize) -> String {
    let flat: String = text
        .chars()
        .map(|c| if c == '\n' || c == '\r' { ' ' } else { c })
        .collect();
    if flat.chars().count() <= max {
        return flat;
    }
    let mut cut: String = flat.chars().take(max).collect();
    cut.push('…');
    cut
}

/// Replaces the home folder in paths with `~`, so a report doesn't carry
/// the user's account name.
fn tidy_paths(line: &str) -> String {
    let Some(home) = directories::BaseDirs::new().map(|d| d.home_dir().to_path_buf()) else {
        return line.to_string();
    };
    let home = home.to_string_lossy();
    if home.len() < 2 {
        return line.to_string();
    }
    line.replace(home.as_ref(), "~")
}

/// The current time as `2026-12-19T07:40:05Z`.
fn utc_now() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    utc_timestamp(secs)
}

fn utc_timestamp(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rest = secs % 86_400;
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn query(url: &str) -> Vec<(String, String)> {
        reqwest::Url::parse(url)
            .unwrap()
            .query_pairs()
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect()
    }

    #[test]
    fn timestamps_are_utc_dates() {
        assert_eq!(utc_timestamp(0), "1970-01-01T00:00:00Z");
        assert_eq!(utc_timestamp(1_766_129_405), "2025-12-19T07:30:05Z");
        assert_eq!(utc_timestamp(951_782_400), "2000-02-29T00:00:00Z");
    }

    #[test]
    fn the_log_keeps_new_messages_once_and_rotates() {
        let dir = std::env::temp_dir().join(format!("velvet-log-{}", fastrand::u64(..)));
        let mut log = Log {
            dir: Some(dir.clone()),
            last: None,
        };
        write_line(&mut log, "Save failed", "disk full");
        write_line(&mut log, "Save failed", "disk full");
        write_line(&mut log, "Crash", "boom\nsecond line");
        let lines = recent_in(&dir, 10);
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert!(lines[0].ends_with(" Save failed: disk full"));
        assert!(lines[1].ends_with(" Crash: boom second line"));
        assert_eq!(recent_in(&dir, 1), lines[1..]);

        // Past the size limit the log moves aside and starts again.
        std::fs::write(dir.join(LOG_FILE), vec![b'x'; MAX_LOG_BYTES as usize + 1]).unwrap();
        write_line(&mut log, "After", "rotation");
        assert_eq!(recent_in(&dir, 10).len(), 1);
        assert!(dir.join("velvet.log.1").is_file());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_bug_report_link_fills_in_the_form() {
        let errors: Vec<String> = (0..40).map(|i| format!("line {i}")).collect();
        let url = bug_report_url(&BugReport {
            version: "0.12.3",
            os: "macOS",
            source: Some("Microsoft Store"),
            recent_errors: &errors,
        });
        assert!(url.starts_with("https://github.com/serbanbjd/velvet/issues/new?"));
        let q = query(&url);
        let get = |k: &str| q.iter().find(|(key, _)| key == k).map(|(_, v)| v.clone());
        assert_eq!(get("template").as_deref(), Some("bug_report.yml"));
        assert_eq!(get("version").as_deref(), Some("0.12.3"));
        assert_eq!(get("os").as_deref(), Some("macOS"));
        assert_eq!(get("source").as_deref(), Some("Microsoft Store"));
        let extra = get("extra").unwrap();
        assert!(extra.contains("line 39") && extra.contains("line 25"));
        assert!(!extra.contains("line 24\n"));
        assert!(url.len() < 8000);
    }

    #[test]
    fn a_report_without_errors_has_no_log_section() {
        let url = bug_report_url(&BugReport {
            version: "1.0.0",
            os: "Linux",
            source: None,
            recent_errors: &[],
        });
        let q = query(&url);
        assert!(!q.iter().any(|(k, _)| k == "extra" || k == "source"));
    }

    #[test]
    fn long_lines_are_cut() {
        assert_eq!(one_line("abcdef", 3), "abc…");
        assert_eq!(one_line("a\r\nb", 10), "a  b");
    }
}
