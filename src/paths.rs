//! Where things are. Every path honours the XDG variables. The system files
//! NIRUSTORE reads (`/etc/os-release`, `/var/run/reboot-required`, the
//! nightly update's reports) can be moved under a test root with
//! `NIRUSTORE_ROOT`, so the tests never depend on the host.
//! (Adapted from NIRUSETTINGS.)
use std::path::{Path, PathBuf};

pub fn home() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"))
}

fn xdg(var: &str, fallback: &str) -> PathBuf {
    std::env::var_os(var)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home().join(fallback))
}

pub fn config_home() -> PathBuf {
    xdg("XDG_CONFIG_HOME", ".config")
}

pub fn data_home() -> PathBuf {
    xdg("XDG_DATA_HOME", ".local/share")
}

pub fn cache_home() -> PathBuf {
    xdg("XDG_CACHE_HOME", ".cache")
}

/// `~/.cache/nirustore`: the last known state, release notes.
pub fn cache_dir() -> PathBuf {
    cache_home().join("nirustore")
}

/// `~/.local/state/nirustore`: the history and the logs of every run.
pub fn state_dir() -> PathBuf {
    xdg("XDG_STATE_HOME", ".local/state").join("nirustore")
}

/// A system path, under `NIRUSTORE_ROOT` when the tests set it.
pub fn system(p: &str) -> PathBuf {
    match std::env::var_os("NIRUSTORE_ROOT").filter(|r| !r.is_empty()) {
        Some(r) => PathBuf::from(r).join(p.trim_start_matches('/')),
        None => PathBuf::from(p),
    }
}

/// NIRUX's own state: `~/.local/share/nirux` (NIRUX_PREFIX moves it).
pub fn nirux_state() -> PathBuf {
    match std::env::var_os("NIRUX_PREFIX").filter(|p| !p.is_empty()) {
        Some(p) => PathBuf::from(p).join("share/nirux"),
        None => home().join(".local/share/nirux"),
    }
}

/// `$HOME/x` -> `~/x`, for display.
pub fn tilde(p: &Path) -> String {
    let h = home();
    match p.strip_prefix(&h) {
        Ok(rest) if h != Path::new("/") => format!("~/{}", rest.display()),
        _ => p.display().to_string(),
    }
}

/// Write a file through a temporary name in the same directory, flushed to
/// disk before the rename.
pub fn write_atomic(p: &Path, data: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let dir = p.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir)?;
    let name = p
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let tmp = dir.join(format!(".{name}.nirustore.{}", std::process::id()));
    let res = (|| {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(data)?;
        f.sync_all()?;
        std::fs::rename(&tmp, p)
    })();
    if res.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    res
}

/// The first directory of `$PATH` with an executable `name`.
pub fn which(name: &str) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    if name.contains('/') {
        let p = PathBuf::from(name);
        return p.is_file().then_some(p);
    }
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|d| d.join(name))
        .find(|p| {
            std::fs::metadata(p)
                .map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
                .unwrap_or(false)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atomic_write_leaves_no_temp() {
        let d = std::env::temp_dir().join(format!("nirustore-paths-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("a.json");
        write_atomic(&f, b"{}").unwrap();
        write_atomic(&f, b"[]").unwrap();
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "[]");
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1);
        std::fs::remove_dir_all(&d).unwrap();
    }
}
