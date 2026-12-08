#![forbid(unsafe_code)]
// SPDX-License-Identifier: GPL-3.0-or-later
//! SigmaOS-hostname-configuration: real hostname management.
//!
//! Static hostname lives in `/etc/hostname` (`SIGMAOS_HOSTNAME_FILE`
//! override for tests); transient and pretty hostnames go through
//! `hostnamectl` (`SIGMAOS_HOSTNAMECTL` override). Validation follows
//! RFC 1123: 1–63 chars per label, alnum + hyphen, no leading/trailing
//! hyphen, total ≤ 253.

use std::fmt;
use std::path::PathBuf;
use std::process::Command;

#[derive(Debug)]
pub enum HostError {
    Io(std::io::Error),
    InvalidHostname(String),
    BackendNotFound,
    BackendFailed { stderr: String },
}

impl fmt::Display for HostError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "io error: {e}"),
            Self::InvalidHostname(n) => write!(f, "invalid hostname {n:?}"),
            Self::BackendNotFound => write!(f, "hostnamectl not found"),
            Self::BackendFailed { stderr } => write!(f, "hostnamectl failed: {}", stderr.trim()),
        }
    }
}

impl std::error::Error for HostError {}

impl From<std::io::Error> for HostError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

/// Validate a hostname per RFC 1123 label rules (single label or
/// dotted FQDN — each label checked).
pub fn validate_hostname(name: &str) -> Result<(), HostError> {
    let name = name.trim();
    if name.is_empty() || name.len() > 253 {
        return Err(HostError::InvalidHostname(name.to_string()));
    }
    for label in name.split('.') {
        if label.is_empty() || label.len() > 63 {
            return Err(HostError::InvalidHostname(name.to_string()));
        }
        if label.starts_with('-') || label.ends_with('-') {
            return Err(HostError::InvalidHostname(name.to_string()));
        }
        if !label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            return Err(HostError::InvalidHostname(name.to_string()));
        }
        // RFC 1123 allows all-numeric labels except a fully numeric TLD
        // is fine; disallow names that are entirely numeric+dots? Keep
        // permissive: labels may be numeric.
    }
    Ok(())
}

/// Hostname configuration backend.
pub struct Hostname {
    file: PathBuf,
    ctl: PathBuf,
}

impl Hostname {
    pub fn new() -> Self {
        Self {
            file: std::env::var_os("SIGMAOS_HOSTNAME_FILE")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("/etc/hostname")),
            ctl: std::env::var_os("SIGMAOS_HOSTNAMECTL")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("hostnamectl")),
        }
    }

    /// Static hostname from the hostname file.
    pub fn static_hostname(&self) -> Result<String, HostError> {
        let text = std::fs::read_to_string(&self.file)?;
        Ok(text.lines().next().unwrap_or("").trim().to_string())
    }

    /// Write the static hostname file (validated, single line + \n).
    pub fn set_static(&self, name: &str) -> Result<(), HostError> {
        validate_hostname(name)?;
        std::fs::write(&self.file, format!("{name}\n"))?;
        Ok(())
    }

    fn ctl_run(&self, args: &[&str]) -> Result<String, HostError> {
        let out = Command::new(&self.ctl)
            .args(args)
            .output()
            .map_err(|_| HostError::BackendNotFound)?;
        if !out.status.success() {
            return Err(HostError::BackendFailed {
                stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
            });
        }
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    }

    /// Pretty hostname (`hostnamectl --pretty`). Empty when unset.
    pub fn pretty(&self) -> Result<String, HostError> {
        let out = self.ctl_run(&["hostname", "--pretty"])?;
        Ok(out.trim().to_string())
    }

    /// Transient (kernel) hostname from `/proc/sys/kernel/hostname`.
    pub fn transient(&self) -> Result<String, HostError> {
        let text = std::fs::read_to_string("/proc/sys/kernel/hostname")?;
        Ok(text.trim().to_string())
    }

    /// Set transient hostname (until reboot) via the `hostname`
    /// binary. Requires privilege; validated first.
    pub fn set_transient(&self, name: &str) -> Result<(), HostError> {
        validate_hostname(name)?;
        let out = Command::new("hostname")
            .arg(name)
            .output()
            .map_err(|_| HostError::BackendNotFound)?;
        if !out.status.success() {
            return Err(HostError::BackendFailed {
                stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
            });
        }
        Ok(())
    }

    /// Set static hostname only (file write, no kernel change).
    /// Alias of [`Self::set_static`] for API symmetry with
    /// [`Self::set_pretty`].
    pub fn set_static_hostname(&self, name: &str) -> Result<(), HostError> {
        self.set_static(name)
    }

    /// Set pretty hostname: `hostnamectl hostname --pretty NAME`.
    pub fn set_pretty(&self, name: &str) -> Result<(), HostError> {
        if name.len() > 256 {
            return Err(HostError::InvalidHostname(name.to_string()));
        }
        self.ctl_run(&["hostname", "--pretty", name])?;
        Ok(())
    }

    /// Set both static (file) and transient (kernel) hostname —
    /// equivalent of `hostnamectl hostname NAME`.
    pub fn set(&self, name: &str) -> Result<(), HostError> {
        validate_hostname(name)?;
        self.set_static(name)?;
        self.ctl_run(&["hostname", name])?;
        Ok(())
    }
}

impl Default for Hostname {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_validate_ok() {
        assert!(validate_hostname("my-host").is_ok());
        assert!(validate_hostname("host.example.com").is_ok());
        assert!(validate_hostname("a1-b2").is_ok());
    }

    #[test]
    fn test_validate_bad() {
        assert!(validate_hostname("").is_err());
        assert!(validate_hostname("-bad").is_err());
        assert!(validate_hostname("bad-").is_err());
        assert!(validate_hostname("bad_name").is_err());
        assert!(validate_hostname("bad name").is_err());
        assert!(validate_hostname(&"a".repeat(64)).is_err());
    }

    #[test]
    fn test_static_file_roundtrip() {
        let dir = std::env::temp_dir().join(format!("sigmaos-host-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("hostname");
        std::env::set_var("SIGMAOS_HOSTNAME_FILE", &f);
        let h = Hostname::new();
        h.set_static("test-host").unwrap();
        assert_eq!(h.static_hostname().unwrap(), "test-host");
        std::env::remove_var("SIGMAOS_HOSTNAME_FILE");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
