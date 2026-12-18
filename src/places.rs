//! Where CoPIA keeps its files on this machine, and the ports it uses, as the
//! Subtexture layout lays them out (tessera resolves the folders):
//! - `~/.config/subtexture/copia/config.toml`: CoPIA's own settings.
//! - `~/.config/subtexture/config.toml`: `[ports]`, shared by the stack.
//! - `~/.config/subtexture/secrets/copia_app_secret`: the browser login secret.
//! - `~/.local/state/subtexture/copia/screens.json`: the saved screens.
//! A file still in the earlier `~/.config/copia/` folder is copied across once.

use std::path::{Path, PathBuf};
use tessera::SubtexturePaths;

const APP: &str = "copia";

fn paths() -> Result<SubtexturePaths, String> {
    SubtexturePaths::from_env().map_err(|e| format!("no home folder to keep CoPIA's files under: {e}"))
}

/// The browser login secret.
pub fn secret_file() -> Result<PathBuf, String> {
    let p = paths()?;
    Ok(brought_over(p.secret_file("copia_app_secret"), &earlier(&p, "app_secret"), true))
}

/// The saved screens.
pub fn screens_file() -> Result<PathBuf, String> {
    let p = paths()?;
    Ok(brought_over(p.subtexture_state_dir().join(APP).join("screens.json"), &earlier(&p, "screens.json"), true))
}

/// CoPIA's own settings file. May not exist.
pub fn config_file() -> Result<PathBuf, String> {
    let p = paths()?;
    Ok(brought_over(p.subtexture_app_config_file(APP), &earlier(&p, "config.toml"), false))
}

fn earlier(p: &SubtexturePaths, name: &str) -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or_else(|| p.home_dir().join(".config"));
    base.join(APP).join(name)
}

/// `new`, after copying `old` to it if `new` is missing and `old` exists.
/// The old file is left in place. A failed copy is reported and `new` returned.
fn brought_over(new: PathBuf, old: &Path, private: bool) -> PathBuf {
    if new.exists() || !old.is_file() {
        return new;
    }
    let copied = (|| -> std::io::Result<()> {
        if let Some(dir) = new.parent() {
            std::fs::create_dir_all(dir)?;
            if private {
                only_the_owner(dir, 0o700)?;
            }
        }
        std::fs::copy(old, &new)?;
        if private {
            only_the_owner(&new, 0o600)?;
        }
        Ok(())
    })();
    match copied {
        Ok(()) => eprintln!("copia: copied {} to {}; the old file can be removed", old.display(), new.display()),
        Err(e) => eprintln!("copia: could not copy {} to {}: {e}", old.display(), new.display()),
    }
    new
}

#[cfg(unix)]
fn only_the_owner(path: &Path, mode: u32) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
}

#[cfg(not(unix))]
fn only_the_owner(_: &Path, _: u32) -> std::io::Result<()> {
    Ok(())
}

/// A service's port: `[ports]` in the stack's shared config.toml, else `default`.
pub fn port(service: &str, default: u16) -> u16 {
    let Ok(p) = paths() else { return default };
    port_in(&std::fs::read_to_string(p.global_config_file()).unwrap_or_default(), service).unwrap_or(default)
}

fn port_in(config: &str, service: &str) -> Option<u16> {
    let table: toml::Table = config.parse().ok()?;
    u16::try_from(table.get("ports")?.get(service)?.as_integer()?).ok()
}

/// A service on this machine, at its port.
pub fn local(service: &str, default: u16) -> String {
    format!("http://127.0.0.1:{}", port(service, default))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_port_is_read_from_the_ports_table_and_nothing_else() {
        let config = "syrinx = 1\n[ports]\nsyrinx = 7400\nhorae = \"7405\"\nbig = 70000\n";
        assert_eq!(port_in(config, "syrinx"), Some(7400));
        assert_eq!(port_in(config, "horae"), None);
        assert_eq!(port_in(config, "big"), None);
        assert_eq!(port_in(config, "pan"), None);
        assert_eq!(port_in("not toml [", "syrinx"), None);
    }

    #[test]
    fn an_earlier_file_is_copied_once_and_kept_private() {
        let d = std::env::temp_dir().join(format!("copia-places-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("old")).unwrap();
        let (old, new) = (d.join("old/secret"), d.join("new/secrets/secret"));
        std::fs::write(&old, "first").unwrap();
        assert_eq!(std::fs::read_to_string(brought_over(new.clone(), &old, true)).unwrap(), "first");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&new).unwrap().permissions().mode() & 0o777, 0o600);
        }
        std::fs::write(&old, "second").unwrap();
        assert_eq!(std::fs::read_to_string(brought_over(new.clone(), &old, true)).unwrap(), "first");
        assert!(old.is_file());
        assert!(!brought_over(d.join("new/none"), &d.join("old/none"), false).exists());
        let _ = std::fs::remove_dir_all(&d);
    }
}
