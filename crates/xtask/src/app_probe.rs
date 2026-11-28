//! Launches the release app and measures it from outside: first frame from `NAMECHANGER_TIMING`
//! against the wall clock at spawn, and memory once the window is idle. Each launch gets its own
//! `NAMECHANGER_DATA_DIR` and quits through the control socket.
//!
//! Memory is recorded twice. The briefing's targets say RSS, but on macOS RSS counts about
//! 80 MB of shared framework pages every AppKit window maps (milestone 02 evidence), so the
//! physical footprint (`vmmap --summary`, what Activity Monitor shows) is recorded beside it.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

use crate::targets::{Record, median};

type Result<T> = std::result::Result<T, String>;

const LAUNCHES: usize = 5;
/// How long the window sits idle before memory is read, as in milestone 02.
const SETTLE: Duration = Duration::from_secs(3);
const FILES: usize = 10_000;

/// Cold start and idle memory over five launches of an empty window, then memory with 10k
/// files imported over three launches. Medians.
pub fn measure(app: &Path) -> Result<Vec<Record>> {
    let mut starts = Vec::new();
    let mut mains = Vec::new();
    let mut idle = Vec::new();
    for _ in 0..LAUNCHES {
        let data = tempfile::tempdir().map_err(|error| error.to_string())?;
        let run = Launch::start(app, data.path(), &[])?;
        starts.push(run.first_frame_ms - run.spawned_ms);
        mains.push(run.main_ms);
        std::thread::sleep(SETTLE);
        idle.push(memory(run.pid())?);
        run.quit();
    }

    let files = tempfile::tempdir().map_err(|error| error.to_string())?;
    let folder = files.path().join("files");
    std::fs::create_dir(&folder).map_err(|error| error.to_string())?;
    for n in 0..FILES {
        let name = if n % 10 == 0 {
            format!("IMG_{n:05}.JPG")
        } else {
            format!("file {n:05} draft.txt")
        };
        std::fs::write(folder.join(&name), &name).map_err(|error| error.to_string())?;
    }
    let mut loaded = Vec::new();
    for _ in 0..3 {
        let data = tempfile::tempdir().map_err(|error| error.to_string())?;
        let run = Launch::start(app, data.path(), &[&folder])?;
        run.wait_for_rows(FILES, Duration::from_secs(60))?;
        std::thread::sleep(SETTLE);
        loaded.push(memory(run.pid())?);
        run.quit();
    }

    let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2);
    let binary = workspace
        .and_then(|workspace| app.strip_prefix(workspace).ok())
        .unwrap_or(app)
        .display()
        .to_string();
    Ok(vec![
        Record::new("cold_start", median(starts), "ms")
            .target(300.)
            .note(format!(
                "spawn to first frame painted, median of {LAUNCHES}, main to frame {:.0} ms, warm page cache",
                median(mains)
            )),
        Record::new(
            "idle_footprint",
            median(idle.iter().map(|m| m.footprint).collect()),
            "MiB",
        )
        .target(60.)
        .note("empty window, physical footprint; the target was written as RSS"),
        Record::new("idle_rss", median(idle.iter().map(|m| m.rss).collect()), "MiB")
            .target(60.)
            .note("empty window, RSS"),
        Record::new(
            "files_10k_footprint",
            median(loaded.iter().map(|m| m.footprint).collect()),
            "MiB",
        )
        .target(150.)
        .note("10k files imported, physical footprint; the target was written as RSS"),
        Record::new(
            "files_10k_rss",
            median(loaded.iter().map(|m| m.rss).collect()),
            "MiB",
        )
        .target(150.)
        .note(format!("10k files imported, RSS, app {binary}")),
    ])
}

/// A running app with its stderr lines.
struct Launch {
    child: Child,
    lines: Receiver<String>,
    socket: PathBuf,
    spawned_ms: f64,
    first_frame_ms: f64,
    main_ms: f64,
}

fn unix_ms() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0., |since| since.as_secs_f64() * 1e3)
}

impl Launch {
    /// Spawns the app and waits for its first frame and its control socket.
    fn start(app: &Path, data: &Path, paths: &[&Path]) -> Result<Self> {
        let spawned_ms = unix_ms();
        let mut child = Command::new(app)
            .args(paths)
            .env("NAMECHANGER_CONTROL", "1")
            .env("NAMECHANGER_TIMING", "1")
            .env("NAMECHANGER_DATA_DIR", data)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| format!("{}: {error}", app.display()))?;
        let stderr = child.stderr.take().ok_or("no stderr")?;
        let (send, lines) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stderr)
                .lines()
                .map_while(std::io::Result::ok)
            {
                if send.send(line).is_err() {
                    break;
                }
            }
        });
        let mut launch = Self {
            child,
            lines,
            socket: PathBuf::new(),
            spawned_ms,
            first_frame_ms: 0.,
            main_ms: 0.,
        };
        let deadline = Instant::now() + Duration::from_secs(20);
        while launch.socket.as_os_str().is_empty() || launch.first_frame_ms == 0. {
            let left = deadline.saturating_duration_since(Instant::now());
            let line = launch.lines.recv_timeout(left).map_err(|_| {
                launch.kill();
                "the app printed no first frame and control socket within 20 s".to_owned()
            })?;
            if let Some(path) = line.strip_prefix("control channel on ") {
                launch.socket = PathBuf::from(path);
            } else if line.starts_with("timing: first-frame") {
                launch.first_frame_ms = field(&line, "unix_ms").unwrap_or(f64::NAN);
                launch.main_ms = field(&line, "main_ms").unwrap_or(f64::NAN);
            }
        }
        Ok(launch)
    }

    fn pid(&self) -> u32 {
        self.child.id()
    }

    fn request(&self, request: &Value) -> Result<Value> {
        let mut stream = UnixStream::connect(&self.socket)
            .map_err(|error| format!("{}: {error}", self.socket.display()))?;
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .map_err(|error| error.to_string())?;
        writeln!(stream, "{request}").map_err(|error| error.to_string())?;
        let mut line = String::new();
        BufReader::new(stream)
            .read_line(&mut line)
            .map_err(|error| error.to_string())?;
        let reply: Value = serde_json::from_str(&line).map_err(|error| error.to_string())?;
        if reply["ok"] == json!(true) {
            Ok(reply)
        } else {
            Err(format!("control socket: {reply}"))
        }
    }

    fn main_window(&self) -> Result<u64> {
        let reply = self.request(&json!({ "request": "windows" }))?;
        reply["windows"]
            .as_array()
            .and_then(|windows| windows.first())
            .and_then(|window| window["id"].as_u64())
            .ok_or_else(|| format!("no window in {reply}"))
    }

    /// Polls the state until the file list shows `rows` rows.
    fn wait_for_rows(&self, rows: usize, timeout: Duration) -> Result<()> {
        let window = self.main_window()?;
        let deadline = Instant::now() + timeout;
        loop {
            let state = self.request(&json!({ "request": "state", "window": window }))?;
            let shown = state["paths"].as_array().map_or(0, Vec::len);
            if shown >= rows {
                return Ok(());
            }
            if Instant::now() > deadline {
                return Err(format!("{shown} of {rows} rows after {timeout:?}"));
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }

    /// Quits through the socket, and kills the app when it is still running after 5 s.
    fn quit(mut self) {
        let asked = self.main_window().and_then(|window| {
            self.request(
                &json!({ "request": "dispatch", "window": window, "command": "app::Quit" }),
            )
        });
        let deadline = Instant::now() + Duration::from_secs(5);
        while asked.is_ok() && Instant::now() < deadline {
            if let Ok(Some(_)) = self.child.try_wait() {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        self.kill();
    }

    fn kill(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_file(&self.socket);
    }
}

/// `key=value` from a `timing:` line.
fn field(line: &str, key: &str) -> Option<f64> {
    line.split_whitespace()
        .find_map(|pair| pair.strip_prefix(key)?.strip_prefix('='))
        .and_then(|value| value.parse().ok())
}

/// Memory of a process, in MiB.
#[derive(Debug, Clone, Copy)]
struct Memory {
    footprint: f64,
    rss: f64,
}

#[cfg(target_os = "macos")]
fn memory(pid: u32) -> Result<Memory> {
    let pid = pid.to_string();
    let run = |program: &str, args: &[&str]| -> Result<String> {
        let out = Command::new(program)
            .args(args)
            .output()
            .map_err(|error| format!("{program}: {error}"))?;
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    };
    let summary = run("vmmap", &["--summary", &pid])?;
    let footprint = summary
        .lines()
        .find_map(|line| line.strip_prefix("Physical footprint:"))
        .and_then(|value| mib(value.trim()))
        .ok_or("vmmap printed no physical footprint")?;
    let rss = run("ps", &["-o", "rss=", "-p", &pid])?
        .trim()
        .parse::<f64>()
        .map_err(|error| format!("ps rss: {error}"))?
        / 1024.;
    Ok(Memory { footprint, rss })
}

/// `30.1M`, `812K`, `1.2G` as vmmap prints them, in MiB.
#[cfg(target_os = "macos")]
fn mib(value: &str) -> Option<f64> {
    let (number, unit) = value.split_at(value.len().checked_sub(1)?);
    let number: f64 = number.parse().ok()?;
    match unit {
        "K" => Some(number / 1024.),
        "M" => Some(number),
        "G" => Some(number * 1024.),
        _ => None,
    }
}

/// RSS and, as the footprint, the private pages from `smaps_rollup`.
#[cfg(not(target_os = "macos"))]
fn memory(pid: u32) -> Result<Memory> {
    let kib = |file: &str, keys: &[&str]| -> Result<f64> {
        let text = std::fs::read_to_string(format!("/proc/{pid}/{file}"))
            .map_err(|error| format!("/proc/{pid}/{file}: {error}"))?;
        Ok(text
            .lines()
            .filter(|line| keys.iter().any(|key| line.starts_with(key)))
            .filter_map(|line| line.split_whitespace().nth(1)?.parse::<f64>().ok())
            .sum())
    };
    Ok(Memory {
        footprint: kib("smaps_rollup", &["Private_Clean:", "Private_Dirty:"])? / 1024.,
        rss: kib("status", &["VmRSS:"])? / 1024.,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timing_fields_parse() {
        let line = "timing: first-frame window=main main_ms=181.20 unix_ms=1764340000123.456";
        assert_eq!(field(line, "main_ms"), Some(181.2));
        assert_eq!(field(line, "unix_ms"), Some(1764340000123.456));
        assert_eq!(field(line, "frame_ms"), None);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn vmmap_sizes_are_mib() {
        assert_eq!(mib("30.5M"), Some(30.5));
        assert_eq!(mib("512K"), Some(0.5));
        assert_eq!(mib("1.5G"), Some(1536.));
        assert_eq!(mib(""), None);
    }
}
