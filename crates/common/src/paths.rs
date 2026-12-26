//! Where woofer keeps its files. woofer reads no variable of its own for a
//! path: a test moves every file by pointing `HOME` at a temporary
//! directory and removing the `XDG_*` variables, which win over it where
//! they apply.

use std::ffi::OsString;
use std::path::PathBuf;

const NAME: &str = "woofer";

/// Every directory woofer uses, and the daemon's socket.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paths {
    /// `$XDG_CONFIG_HOME/woofer`, else `~/.config/woofer`, so a dotfiles
    /// repository can carry it.
    pub config: PathBuf,
    /// `$XDG_DATA_HOME/woofer`, else `~/.local/share/woofer`: history and
    /// stats, out of Caches, which a Mac may clear.
    pub data: PathBuf,
    /// `voices` in the data directory: a directory for each of the user's
    /// own voices, which say lists beside its own.
    pub voices: PathBuf,
    /// `~/Library/Caches/woofer`.
    pub cache: PathBuf,
    /// `~/Library/Logs/woofer`.
    pub logs: PathBuf,
    /// The daemon's socket, in the cache directory.
    pub socket: PathBuf,
}

impl Paths {
    /// The paths with `var` as the environment.
    pub fn resolve(var: impl Fn(&str) -> Option<OsString>) -> Paths {
        let home = home_in(&var);
        // The XDG specification ignores a relative path, as an empty one is.
        let xdg = |name: &str| var(name).map(PathBuf::from).filter(|dir| dir.is_absolute());

        let config = xdg("XDG_CONFIG_HOME")
            .unwrap_or_else(|| home.join(".config"))
            .join(NAME);
        let data = xdg("XDG_DATA_HOME")
            .unwrap_or_else(|| home.join(".local").join("share"))
            .join(NAME);
        let library = home.join("Library");
        let cache = library.join("Caches").join(NAME);

        Paths {
            config,
            voices: data.join("voices"),
            data,
            socket: cache.join("woofer.sock"),
            cache,
            logs: library.join("Logs").join(NAME),
        }
    }

    /// The paths in this process's environment.
    pub fn here() -> Paths {
        Paths::resolve(|name| std::env::var_os(name))
    }
}

/// The home directory in `var`'s environment: `HOME`, else the current
/// directory.
fn home_in(var: impl Fn(&str) -> Option<OsString>) -> PathBuf {
    var("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

/// The home directory every path here is under, and `~` stands for.
pub fn home() -> PathBuf {
    home_in(|name| std::env::var_os(name))
}

pub fn config_dir() -> PathBuf {
    Paths::here().config
}

pub fn config_file() -> PathBuf {
    config_dir().join("config.toml")
}

/// The vocabulary say and listen share, beside `config.toml`.
pub fn vocabulary_file() -> PathBuf {
    config_dir().join("vocabulary.txt")
}

pub fn data_dir() -> PathBuf {
    Paths::here().data
}

/// The user's own voices, a directory each.
pub fn voices_dir() -> PathBuf {
    Paths::here().voices
}

pub fn db_file() -> PathBuf {
    data_dir().join("woofer.db")
}

pub fn history_file() -> PathBuf {
    data_dir().join("history.txt")
}

pub fn cache_dir() -> PathBuf {
    Paths::here().cache
}

pub fn log_dir() -> PathBuf {
    Paths::here().logs
}

pub fn socket() -> PathBuf {
    Paths::here().socket
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::path::Path;

    /// An environment holding only `vars`.
    fn env(vars: &[(&str, &str)]) -> impl Fn(&str) -> Option<OsString> {
        let vars: HashMap<String, OsString> = vars
            .iter()
            .map(|&(k, v)| (k.to_string(), OsString::from(v)))
            .collect();
        move |name| vars.get(name).cloned()
    }

    #[test]
    fn a_mac_keeps_its_files_where_the_two_tools_did() {
        let p = Paths::resolve(env(&[("HOME", "/Users/me")]));
        let home = Path::new("/Users/me");
        assert_eq!(p.config, home.join(".config").join("woofer"));
        assert_eq!(p.data, home.join(".local").join("share").join("woofer"));
        assert_eq!(p.voices, p.data.join("voices"));
        assert_eq!(p.cache, home.join("Library").join("Caches").join("woofer"));
        assert_eq!(p.logs, home.join("Library").join("Logs").join("woofer"));
        assert_eq!(p.socket, p.cache.join("woofer.sock"));
    }

    #[test]
    fn xdg_moves_config_and_data_only() {
        let p = Paths::resolve(env(&[
            ("HOME", "/Users/me"),
            ("XDG_CONFIG_HOME", "/x/config"),
            ("XDG_DATA_HOME", "/x/data"),
            ("XDG_CACHE_HOME", "/x/cache"),
            ("XDG_RUNTIME_DIR", "/run/user/1"),
        ]));
        assert_eq!(p.config, Path::new("/x/config").join("woofer"));
        assert_eq!(p.data, Path::new("/x/data").join("woofer"));
        assert_eq!(p.voices, Path::new("/x/data").join("woofer").join("voices"));
        let library = Path::new("/Users/me").join("Library");
        assert_eq!(p.cache, library.join("Caches").join("woofer"));
        assert_eq!(p.logs, library.join("Logs").join("woofer"));
        assert_eq!(p.socket, p.cache.join("woofer.sock"));
    }

    #[test]
    fn an_empty_or_relative_xdg_variable_is_ignored() {
        let p = Paths::resolve(env(&[
            ("HOME", "/Users/me"),
            ("XDG_CONFIG_HOME", "rel"),
            ("XDG_DATA_HOME", ""),
        ]));
        let home = Path::new("/Users/me");
        assert_eq!(p.config, home.join(".config").join("woofer"));
        assert_eq!(p.data, home.join(".local").join("share").join("woofer"));
    }
}
