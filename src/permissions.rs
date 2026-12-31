//! What a script may touch outside itself: `--sandbox` and the `--allow-*`
//! options of `def run` and `def check`.
//!
//! Without any of them a script may do everything. With at least one, it may
//! do only what they allow, plus read the files in its own folder (its
//! templates, modules and snapshots).

use std::path::{Path, PathBuf};

use crate::error::{DefError, DefResult, ErrorCode};

#[derive(Debug, Clone, PartialEq)]
enum Grant<T> {
    All,
    /// Only what is listed; nothing when the list is empty.
    Only(Vec<T>),
}

impl<T> Grant<T> {
    /// From an option's values: absent grants nothing, no value grants all.
    fn from_option(values: Option<Vec<T>>) -> Grant<T> {
        match values {
            None => Grant::Only(Vec::new()),
            Some(values) if values.is_empty() => Grant::All,
            Some(values) => Grant::Only(values),
        }
    }

    fn allows(&self, matches: impl Fn(&T) -> bool) -> bool {
        match self {
            Grant::All => true,
            Grant::Only(granted) => granted.iter().any(matches),
        }
    }
}

/// A host the script may connect to: `api.example.com`, `localhost:3000`
/// (that port only) or `*.example.com` (any subdomain).
#[derive(Debug, Clone, PartialEq)]
pub struct HostGrant {
    host: String,
    port: Option<u16>,
    subdomains: bool,
}

impl HostGrant {
    pub fn parse(text: &str) -> Result<HostGrant, String> {
        let invalid = || {
            format!("'{text}' is not a host; write it like api.example.com, localhost:3000 or *.example.com")
        };
        let (subdomains, host) = match text.strip_prefix("*.") {
            Some(rest) => (true, rest),
            None => (false, text),
        };
        if host.is_empty() || host.contains(['/', '\\', '@', '?', '#', '*', '%']) || host.contains(char::is_whitespace) {
            return Err(invalid());
        }
        // Parsed the way request URLs are, so both sides normalize alike
        // (case, international names, IP address spellings).
        let url = ureq::get(&format!("http://{host}/")).request_url().map_err(|_| invalid())?;
        let after_brackets = host.rsplit(']').next().unwrap_or(host);
        let port = after_brackets.contains(':').then(|| url.port().unwrap_or(80));
        Ok(HostGrant { host: normalize_host(url.host()), port, subdomains })
    }

    fn matches(&self, host: &str, port: u16) -> bool {
        let host_matches = if self.subdomains {
            host.strip_suffix(&self.host).is_some_and(|rest| rest.len() > 1 && rest.ends_with('.'))
        } else {
            host == self.host
        };
        host_matches && self.port.is_none_or(|granted| granted == port)
    }
}

/// `example.com.` is the same host as `example.com`.
fn normalize_host(host: &str) -> String {
    host.trim_end_matches('.').to_ascii_lowercase()
}

/// A file, or a folder with everything in it.
#[derive(Debug, Clone, PartialEq)]
pub struct PathGrant(PathBuf);

impl PathGrant {
    /// Relative paths are relative to the current directory, as is usual on
    /// a command line.
    pub fn parse(text: &str) -> Result<PathGrant, String> {
        if text.is_empty() {
            return Err("the path is empty".to_string());
        }
        real_path(Path::new(text))
            .map(PathGrant)
            .ok_or_else(|| format!("'{text}' does not lead to a file or folder"))
    }
}

pub fn parse_env_name(text: &str) -> Result<String, String> {
    if text.is_empty() || text.contains('=') || text.contains('*') {
        return Err(format!("'{text}' is not the name of an environment variable"));
    }
    Ok(text.to_string())
}

/// `path` with symbolic links and `..` resolved, so a path can't look like it
/// is inside a folder while leading out of it. The path, or the end of it,
/// may not exist yet. `None` when it can't be told where it leads: a broken
/// link, or `..` after a folder that doesn't exist.
fn real_path(path: &Path) -> Option<PathBuf> {
    let path = if path.as_os_str().is_empty() { Path::new(".") } else { path };
    if let Ok(real) = path.canonicalize() {
        return Some(real);
    }
    if path.symlink_metadata().is_ok() {
        return None;
    }
    let name = path.file_name()?;
    Some(real_path(path.parent()?)?.join(name))
}

#[derive(Debug, Clone, PartialEq)]
pub struct Permissions {
    net: Grant<HostGrant>,
    read: Grant<PathGrant>,
    write: Grant<PathGrant>,
    env: Grant<String>,
}

impl Default for Permissions {
    /// Everything is allowed.
    fn default() -> Self {
        Permissions { net: Grant::All, read: Grant::All, write: Grant::All, env: Grant::All }
    }
}

impl Permissions {
    /// Only what the options grant: `None` for an option that was not given,
    /// an empty list for one given without values, which grants everything of
    /// its kind.
    pub fn restricted(
        net: Option<Vec<HostGrant>>,
        read: Option<Vec<PathGrant>>,
        write: Option<Vec<PathGrant>>,
        env: Option<Vec<String>>,
    ) -> Permissions {
        Permissions {
            net: Grant::from_option(net),
            read: Grant::from_option(read),
            write: Grant::from_option(write),
            env: Grant::from_option(env),
        }
    }

    /// Lets the script read its own folder.
    pub fn with_script_folder(mut self, folder: &Path) -> Permissions {
        if let (Grant::Only(granted), Some(real)) = (&mut self.read, real_path(folder)) {
            granted.push(PathGrant(real));
        }
        self
    }

    pub fn restricts_net(&self) -> bool {
        self.net != Grant::All
    }

    pub fn allows_host(&self, host: &str, port: u16) -> bool {
        let host = normalize_host(host);
        self.net.allows(|granted| granted.matches(&host, port))
    }

    pub fn check_host(&self, host: &str, port: u16) -> DefResult<()> {
        if self.allows_host(host, port) {
            return Ok(());
        }
        Err(net_denied(host, port))
    }

    pub fn check_read(&self, path: &Path) -> DefResult<()> {
        check_path(&self.read, path, "reading", "--allow-read")
    }

    pub fn check_write(&self, path: &Path) -> DefResult<()> {
        check_path(&self.write, path, "writing", "--allow-write")
    }

    pub fn check_env(&self, name: &str) -> DefResult<()> {
        if self.env.allows(|granted| granted == name) {
            return Ok(());
        }
        Err(denied(
            format!("reading environment variable '{name}' is not allowed"),
            format!("allow it with --allow-env={name}"),
        ))
    }
}

pub fn net_denied(host: &str, port: u16) -> DefError {
    denied(
        format!("connecting to '{host}:{port}' is not allowed"),
        format!("allow it with --allow-net={host}"),
    )
}

fn check_path(grant: &Grant<PathGrant>, path: &Path, action: &str, option: &str) -> DefResult<()> {
    if *grant == Grant::All {
        return Ok(());
    }
    let real = real_path(path);
    if real.as_ref().is_some_and(|real| grant.allows(|granted| real.starts_with(&granted.0))) {
        return Ok(());
    }
    let shown = path.display();
    Err(denied(
        format!("{action} '{shown}' is not allowed"),
        format!("allow it with {option}={shown}"),
    ))
}

/// Not `DefError::request`: those are retried by `.retries(n)`.
fn denied(message: String, hint: String) -> DefError {
    DefError::runtime(message).with_code(ErrorCode::PermissionDenied).with_hint(hint)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn allows(grant: &str, host: &str, port: u16) -> bool {
        HostGrant::parse(grant).unwrap().matches(&normalize_host(host), port)
    }

    #[test]
    fn hosts_match_exactly() {
        assert!(allows("api.example.com", "api.example.com", 443));
        assert!(allows("API.example.com", "api.example.com.", 80));
        assert!(!allows("api.example.com", "example.com", 443));
        assert!(!allows("api.example.com", "evil-api.example.com", 443));
        assert!(!allows("api.example.com", "api.example.com.evil.com", 443));
        assert!(!allows("example.com", "api.example.com", 443));
    }

    #[test]
    fn a_port_narrows_the_grant() {
        assert!(allows("localhost:3000", "localhost", 3000));
        assert!(!allows("localhost:3000", "localhost", 3001));
        assert!(allows("localhost:80", "localhost", 80));
        assert!(!allows("localhost:80", "localhost", 8080), ":80 must not become any port");
        assert!(allows("[::1]:80", "[::1]", 80));
        assert!(!allows("[::1]:80", "[::1]", 81));
        assert!(allows("[::1]", "[::1]", 81));
    }

    #[test]
    fn wildcards_match_subdomains_only() {
        assert!(allows("*.example.com", "api.example.com", 443));
        assert!(allows("*.example.com", "a.b.example.com", 443));
        assert!(!allows("*.example.com", "example.com", 443));
        assert!(!allows("*.example.com", "evilexample.com", 443));
    }

    #[test]
    fn rejects_what_is_not_a_host() {
        for text in ["", "*", "*.", "https://api.example.com", "api.example.com/users", "a b", "user@host", "a*.com", "host:x"] {
            assert!(HostGrant::parse(text).is_err(), "{text:?} should be rejected");
        }
        assert!(parse_env_name("").is_err());
        assert!(PathGrant::parse("").is_err());
    }

    #[test]
    fn restricted_without_grants_denies_everything() {
        let none = Permissions::restricted(None, None, None, None);
        assert!(none.check_host("example.com", 443).is_err());
        assert!(none.check_read(Path::new("Cargo.toml")).is_err());
        assert!(none.check_write(Path::new("x.txt")).is_err());
        assert!(none.check_env("HOME").is_err());
        let all = Permissions::restricted(Some(vec![]), Some(vec![]), Some(vec![]), Some(vec![]));
        assert_eq!(all, Permissions::default());
    }

    #[test]
    fn paths_cannot_escape_a_granted_folder() {
        let root = std::env::temp_dir().join(format!("def-perm-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let inside = root.join("in");
        std::fs::create_dir_all(&inside).unwrap();
        std::fs::create_dir_all(root.join("in-other")).unwrap();
        std::fs::write(root.join("secret.txt"), "s").unwrap();

        let grant = PathGrant::parse(inside.to_str().unwrap()).unwrap();
        let permissions = Permissions::restricted(None, None, Some(vec![grant]), None);
        let ok = |path: &str| permissions.check_write(&inside.join(path)).is_ok();

        assert!(ok("a.txt"));
        assert!(ok("new/deep/a.txt"), "folders that don't exist yet");
        assert!(ok("../in/a.txt"));
        assert!(!ok("../secret.txt"));
        assert!(!ok("../in-other/a.txt"), "a name that only starts the same");
        assert!(!ok("missing/../../secret.txt"));
        assert!(!ok("/etc/passwd"));

        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            symlink(root.join("secret.txt"), inside.join("link")).unwrap();
            symlink(root.join("not-yet.txt"), inside.join("broken")).unwrap();
            symlink(&root, inside.join("up")).unwrap();
            assert!(!ok("link"));
            assert!(!ok("broken"), "writing through it would create a file outside");
            assert!(!ok("up/new.txt"));
        }
        std::fs::remove_dir_all(&root).unwrap();
    }
}
