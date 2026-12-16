use std::cell::Cell;
use std::fs::{self, Permissions};
use std::io::ErrorKind;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::thread;

use serde::{Deserialize, Serialize};

use crate::failure::Failure;

const RUNS: &str = "target/e2e";
const HELD: &str = "held.json";
const PRIVATE: u32 = 0o700;

pub(crate) const XDG_DATA: &str = "xdg/data";
pub(crate) const XDG_CACHE: &str = "xdg/cache";
pub(crate) const XDG_CONFIG: &str = "xdg/config";
pub(crate) const XDG_STATE: &str = "xdg/state";
pub(crate) const XDG_RUNTIME: &str = "xdg/runtime";

thread_local! {
    static LAUNCHES: Cell<u32> = const { Cell::new(0) };
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Held {
    pub(crate) pid: u32,
    pub(crate) probe_port: u16,
    pub(crate) mcp_port: u16,
}

pub(crate) fn repo_root() -> &'static Path {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    manifest.parent().unwrap_or(manifest)
}

pub(crate) fn test_path() -> PathBuf {
    thread::current()
        .name()
        .unwrap_or("unnamed")
        .split("::")
        .collect()
}

pub(crate) fn fresh() -> Result<PathBuf, Failure> {
    let launch = LAUNCHES.get().saturating_add(1);
    LAUNCHES.set(launch);
    let base = repo_root().join(RUNS).join(test_path());
    let dir = if launch == 1 {
        refuse_held(&base)?;
        remove(&base)?;
        base
    } else {
        base.join(format!("app-{launch}"))
    };
    for xdg in [XDG_DATA, XDG_CACHE, XDG_CONFIG, XDG_STATE, XDG_RUNTIME] {
        fs::create_dir_all(dir.join(xdg))
            .map_err(|e| Failure::new(format!("cannot create {}: {e}", dir.join(xdg).display())))?;
    }
    let runtime = dir.join(XDG_RUNTIME);
    fs::set_permissions(&runtime, Permissions::from_mode(PRIVATE))
        .map_err(|e| Failure::new(format!("cannot make {} private: {e}", runtime.display())))?;
    Ok(dir)
}

pub(crate) fn hold(dir: &Path, held: &Held) -> Result<(), String> {
    let text = serde_json::to_string_pretty(held).map_err(|e| e.to_string())?;
    fs::write(dir.join(HELD), text).map_err(|e| e.to_string())
}

fn refuse_held(dir: &Path) -> Result<(), Failure> {
    let Ok(text) = fs::read_to_string(dir.join(HELD)) else {
        return Ok(());
    };
    let Ok(held) = serde_json::from_str::<Held>(&text) else {
        return Ok(());
    };
    if Path::new("/proc").join(held.pid.to_string()).exists() {
        return Err(Failure::new(format!(
            "an app held by an earlier run still uses {} (pid {}); stop it with `kill {}` first",
            dir.display(),
            held.pid,
            held.pid
        )));
    }
    Ok(())
}

fn remove(dir: &Path) -> Result<(), Failure> {
    match fs::remove_dir_all(dir) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        Err(e) => Err(Failure::new(format!(
            "cannot clear the run directory {}: {e}",
            dir.display()
        ))),
    }
}
