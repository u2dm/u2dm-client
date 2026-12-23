use std::collections::BTreeSet;
use std::ffi::{OsStr, OsString};
use std::fs::{self, File};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant, SystemTime};
use std::{env, io, thread};

use serde::Serialize;
use serde_json::{Value, json};
use u2dm_probe::catalog::Catalog;
use u2dm_probe::timeline::TimelineDump;

use crate::demo::{DATA, Demo, SETTINGS};
use crate::failure::Failure;
use crate::probe::Probe;
use crate::run_dir::{self, XDG_CACHE, XDG_CONFIG, XDG_DATA, XDG_RUNTIME, XDG_STATE};

pub(crate) const BIN_VAR: &str = "U2DM_E2E_BIN";
const DEFAULT_BINARY: &str = "target/inspect/u2dm";
const BUILD_HINT: &str = "run `scripts/u2dm-drive build` (`just e2e` does)";
const SOURCES_RECORD: &str = "d";
const STARTUP: Duration = Duration::from_secs(60);
const STARTUP_POLL: Duration = Duration::from_millis(100);
const LOG: &str = "app.log";
const LAUNCH_RECORD: &str = "app.json";
const STORED_SETTINGS: &str = "settings.json";
const OWN_FIXTURE: &str = "data.json";
const LOG_TAIL_LINES: usize = 30;

const DROPPED: [&str; 8] = [
    "DISPLAY",
    "WAYLAND_DISPLAY",
    "WAYLAND_SOCKET",
    "DBUS_SESSION_BUS_ADDRESS",
    "LANG",
    "LANGUAGE",
    "TZ",
    "RUST_LOG",
];
const DROPPED_PREFIXES: [&str; 4] = ["LC_", "U2DM_", "SLINT_", "XDG_"];
const KEPT_XDG: [&str; 2] = ["XDG_CONFIG_DIRS", "XDG_DATA_DIRS"];

static BINARY: OnceLock<Result<PathBuf, String>> = OnceLock::new();
static CATALOG: OnceLock<Result<Catalog, String>> = OnceLock::new();
static TAKEN_PORTS: Mutex<BTreeSet<u16>> = Mutex::new(BTreeSet::new());

pub(crate) struct Launched {
    pub(crate) child: Child,
    pub(crate) probe_port: u16,
    pub(crate) mcp_port: u16,
}

#[derive(Serialize)]
struct LaunchRecord<'a> {
    pid: u32,
    binary: &'a Path,
    probe_port: u16,
    mcp_port: u16,
    arguments: &'a [&'static str],
    environment: &'a [(String, String)],
}

pub(crate) fn start(demo: Demo, dir: &Path) -> Result<Launched, Failure> {
    let binary = binary()?;
    let demo = keep_fixture(keep_settings(demo, dir)?, dir)?;
    demo.check(catalog(&binary)?)?;
    let arguments = demo.arguments();
    let demo_variables = demo.into_variables()?;
    let probe_port = free_port()?;
    let mcp_port = free_port()?;
    let log = File::create(dir.join(LOG))
        .map_err(|e| Failure::new(format!("cannot create {}: {e}", dir.join(LOG).display())))?;
    let errors = log
        .try_clone()
        .map_err(|e| Failure::new(format!("cannot share the log file: {e}")))?;
    let mut variables = harness_variables(dir, probe_port, mcp_port);
    variables.extend(demo_variables);
    let child = Command::new(&binary)
        .args(&arguments)
        .current_dir(run_dir::repo_root())
        .env_clear()
        .envs(inherited())
        .envs(variables.iter().map(|(key, value)| (key, value)))
        .stdin(Stdio::null())
        .stdout(log)
        .stderr(errors)
        .spawn()
        .map_err(|e| Failure::new(format!("cannot start {}: {e}", binary.display())))?;
    let record = LaunchRecord {
        pid: child.id(),
        binary: &binary,
        probe_port,
        mcp_port,
        arguments: &arguments,
        environment: &variables,
    };
    if let Ok(text) = serde_json::to_string_pretty(&record) {
        drop(fs::write(dir.join(LAUNCH_RECORD), text));
    }
    Ok(Launched {
        child,
        probe_port,
        mcp_port,
    })
}

fn keep_settings(demo: Demo, dir: &Path) -> Result<Demo, Failure> {
    let Some(stored) = demo.stored_settings() else {
        return Ok(demo);
    };
    let file = write_json(dir.join(STORED_SETTINGS), stored)?;
    Ok(demo.with(SETTINGS, &format!("file={}", file.display())))
}

fn keep_fixture(demo: Demo, dir: &Path) -> Result<Demo, Failure> {
    let Some(data) = demo.own_fixture() else {
        return Ok(demo);
    };
    let file = write_json(dir.join(OWN_FIXTURE), data)?;
    Ok(demo.with(DATA, &file.display().to_string()))
}

fn write_json(file: PathBuf, value: &Value) -> Result<PathBuf, Failure> {
    fs::write(&file, value.to_string())
        .map_err(|e| Failure::new(format!("cannot write {}: {e}", file.display())))?;
    Ok(file)
}

pub(crate) fn wait_up(child: &mut Child, probe: &Probe, dir: &Path) -> Result<(), Failure> {
    let deadline = Instant::now() + STARTUP;
    loop {
        if let Ok(Some(status)) = child.try_wait() {
            return Err(
                Failure::new(format!("the app exited while starting ({status})"))
                    .with(log_tail(dir))
                    .with(format!("run directory: {}", dir.display())),
            );
        }
        if probe.text("/health").is_ok() && probe.json::<TimelineDump>("/timeline").is_ok() {
            return Ok(());
        }
        if Instant::now() > deadline {
            return Err(Failure::new(format!(
                "the app did not answer its probe within {}s",
                STARTUP.as_secs()
            ))
            .with(log_tail(dir))
            .with(format!("run directory: {}", dir.display())));
        }
        thread::sleep(STARTUP_POLL);
    }
}

pub(crate) fn log_tail(dir: &Path) -> String {
    let Ok(text) = fs::read_to_string(dir.join(LOG)) else {
        return String::new();
    };
    let lines: Vec<&str> = text.lines().collect();
    let tail = lines
        .iter()
        .skip(lines.len().saturating_sub(LOG_TAIL_LINES))
        .map(|line| readable(line))
        .collect::<Vec<_>>()
        .join("\n");
    format!("the log ends:\n{tail}")
}

pub(crate) fn log_message(line: &str) -> Option<String> {
    let parsed: Value = serde_json::from_str(line).ok()?;
    parsed
        .get("fields")
        .and_then(|fields| fields.get("message"))
        .and_then(Value::as_str)
        .map(str::to_owned)
}

pub(crate) fn log_fields(line: &str) -> Value {
    serde_json::from_str::<Value>(line)
        .ok()
        .and_then(|parsed| parsed.get("fields").cloned())
        .unwrap_or_else(|| json!({ "message": line }))
}

fn readable(line: &str) -> String {
    let Ok(parsed) = serde_json::from_str::<Value>(line) else {
        return line.to_owned();
    };
    let level = parsed.get("level").and_then(Value::as_str).unwrap_or("");
    let target = parsed.get("target").and_then(Value::as_str).unwrap_or("");
    let message = log_message(line).unwrap_or_default();
    format!("  {level} {target}: {message}")
}

fn binary() -> Result<PathBuf, Failure> {
    BINARY
        .get_or_init(find_binary)
        .clone()
        .map_err(Failure::new)
}

fn find_binary() -> Result<PathBuf, String> {
    if let Some(chosen) = env::var_os(BIN_VAR) {
        let chosen = PathBuf::from(chosen);
        return if chosen.is_file() {
            Ok(chosen)
        } else {
            Err(format!(
                "{BIN_VAR} names {}, which is not a file",
                chosen.display()
            ))
        };
    }
    let binary = run_dir::repo_root().join(DEFAULT_BINARY);
    let built = modified(&binary).map_err(|_| {
        format!(
            "there is no demo build at {}: {BUILD_HINT}",
            binary.display()
        )
    })?;
    let changed = compiled_sources(&binary)?
        .into_iter()
        .find(|source| modified(source).map_or(true, |at| at > built));
    match changed {
        Some(source) => Err(format!(
            "{} changed after the demo build at {}: {BUILD_HINT}",
            source.display(),
            binary.display()
        )),
        None => Ok(binary),
    }
}

fn compiled_sources(binary: &Path) -> Result<Vec<PathBuf>, String> {
    let record = binary.with_extension(SOURCES_RECORD);
    let text = fs::read_to_string(&record)
        .map_err(|e| format!("cannot read {}: {e}: {BUILD_HINT}", record.display()))?;
    let escaped_spaces_hidden = text.replace("\\ ", "\0");
    let (_, sources) = escaped_spaces_hidden
        .split_once(": ")
        .ok_or_else(|| format!("{} names no sources: {BUILD_HINT}", record.display()))?;
    Ok(sources
        .split_ascii_whitespace()
        .map(|source| PathBuf::from(source.replace('\0', " ")))
        .collect())
}

fn modified(path: &Path) -> io::Result<SystemTime> {
    fs::metadata(path)?.modified()
}

fn catalog(binary: &Path) -> Result<&'static Catalog, Failure> {
    CATALOG
        .get_or_init(|| read_catalog(binary))
        .as_ref()
        .map_err(|e| Failure::new(e.clone()))
}

fn read_catalog(binary: &Path) -> Result<Catalog, String> {
    let output = Command::new(binary)
        .arg("--demo-scenarios")
        .current_dir(run_dir::repo_root())
        .env_clear()
        .envs(inherited())
        .env("U2DM_ASSERT_DEMO", "1")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("cannot run {} --demo-scenarios: {e}", binary.display()))?;
    if !output.status.success() {
        return Err(format!(
            "{} --demo-scenarios failed ({}): {}",
            binary.display(),
            output.status,
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    serde_json::from_slice(&output.stdout)
        .map_err(|e| format!("the demo build's scenario catalog did not parse: {e}"))
}

fn free_port() -> Result<u16, Failure> {
    let mut taken = TAKEN_PORTS.lock().unwrap_or_else(PoisonError::into_inner);
    for _ in 0..64 {
        let listener = TcpListener::bind(("127.0.0.1", 0))
            .map_err(|e| Failure::new(format!("cannot find a free port: {e}")))?;
        let port = listener
            .local_addr()
            .map_err(|e| Failure::new(format!("cannot read a free port: {e}")))?
            .port();
        drop(listener);
        if taken.insert(port) {
            return Ok(port);
        }
    }
    Err(Failure::new("every free port the system offered was taken"))
}

fn inherited() -> impl Iterator<Item = (OsString, OsString)> {
    env::vars_os().filter(|(key, _)| !dropped(key))
}

fn dropped(key: &OsStr) -> bool {
    let Some(key) = key.to_str() else {
        return false;
    };
    if KEPT_XDG.contains(&key) {
        return false;
    }
    DROPPED.contains(&key)
        || DROPPED_PREFIXES
            .iter()
            .any(|prefix| key.starts_with(prefix))
}

fn harness_variables(dir: &Path, probe_port: u16, mcp_port: u16) -> Vec<(String, String)> {
    let within = |relative: &str| dir.join(relative).display().to_string();
    vec![
        ("U2DM_ASSERT_DEMO".to_owned(), "1".to_owned()),
        ("U2DM_PROBE_PORT".to_owned(), probe_port.to_string()),
        ("U2DM_LOG_FORMAT".to_owned(), "json".to_owned()),
        ("RUST_LOG".to_owned(), "u2dm=debug".to_owned()),
        ("RUST_BACKTRACE".to_owned(), "1".to_owned()),
        ("SLINT_BACKEND".to_owned(), "headless".to_owned()),
        ("SLINT_MCP_PORT".to_owned(), mcp_port.to_string()),
        ("SLINT_EMIT_DEBUG_INFO".to_owned(), "1".to_owned()),
        ("LANG".to_owned(), "en_US.UTF-8".to_owned()),
        ("LC_TIME".to_owned(), "POSIX".to_owned()),
        ("TZ".to_owned(), "UTC0".to_owned()),
        ("XDG_DATA_HOME".to_owned(), within(XDG_DATA)),
        ("XDG_CACHE_HOME".to_owned(), within(XDG_CACHE)),
        ("XDG_CONFIG_HOME".to_owned(), within(XDG_CONFIG)),
        ("XDG_STATE_HOME".to_owned(), within(XDG_STATE)),
        ("XDG_RUNTIME_DIR".to_owned(), within(XDG_RUNTIME)),
    ]
}
