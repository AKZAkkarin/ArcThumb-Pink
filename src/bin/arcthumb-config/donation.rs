//! Post-update donation prompt.
//!
//! The GUI offers a support link once after the user installs a newer
//! build. Whether it shows is decided by comparing the running version
//! with the one recorded in `HKCU\Software\ArcThumb` — `LastRunVersion`
//! — so the prompt fires on the first launch after an update and not
//! again until the next one. Registry errors are swallowed: the prompt
//! is a nicety and must never get in the way of the settings window.
//!
//! `LastSeenVersion` (the newest upstream release tag, written by
//! builds that still had the update checker) is read only as a
//! fallback for installs that predate the `LastRunVersion` key.

use std::os::windows::process::CommandExt;

use winreg::RegKey;
use winreg::enums::*;

/// After this many donation-prompt dismissals we stop showing it.
const MAX_DONATION_SKIPS: u32 = 3;

/// Current version baked in at compile time from `Cargo.toml`.
const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Running version. `ARCTHUMB_FAKE_VERSION` overrides it at runtime so
/// the prompt can be exercised without cutting a release.
fn current_version() -> &'static str {
    static CACHE: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    CACHE
        .get_or_init(|| {
            std::env::var("ARCTHUMB_FAKE_VERSION").unwrap_or_else(|_| CURRENT_VERSION.to_string())
        })
        .as_str()
}

/// Parse a `major.minor.patch` version, ignoring a leading `v` and any
/// pre-release / build suffix (`0.12.0-pink.2.3` → `(0, 12, 0)`).
fn parse_version(s: &str) -> Option<(u32, u32, u32)> {
    let s = s.strip_prefix('v').unwrap_or(s);
    let core = s.split(['-', '+']).next().unwrap_or(s);
    let mut parts = core.splitn(3, '.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.parse().ok()?;
    Some((major, minor, patch))
}

fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_version(latest), parse_version(current)) {
        (Some(l), Some(c)) => l > c,
        _ => false,
    }
}

// ── registry helpers ─────────────────────────────────────────────

fn open_key() -> Option<RegKey> {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey("Software\\ArcThumb")
        .ok()
}

fn open_or_create_key() -> Option<RegKey> {
    RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey("Software\\ArcThumb")
        .ok()
        .map(|(k, _)| k)
}

fn read_dword(key: &RegKey, name: &str) -> Option<u32> {
    key.get_value::<u32, _>(name).ok()
}

fn read_string(key: &RegKey, name: &str) -> Option<String> {
    key.get_value::<String, _>(name).ok()
}

// ── donation prompt ──────────────────────────────────────────────

/// If the user just updated (running version > the version that last
/// ran), returns the running version string for the donation dialog.
/// Returns `None` if the prompt should be suppressed.
pub fn should_show_donation() -> Option<String> {
    let key = open_key()?;

    // Permanently dismissed?
    if read_dword(&key, "DonationDismissed") == Some(1) {
        return None;
    }
    // Too many skips?
    if read_dword(&key, "DonationSkipCount").unwrap_or(0) >= MAX_DONATION_SKIPS {
        return None;
    }

    let last_run =
        read_string(&key, "LastRunVersion").or_else(|| read_string(&key, "LastSeenVersion"))?;
    donation_version_to_offer(current_version(), &last_run)
}

/// Pure core of [`should_show_donation`]: offer the prompt iff the
/// running binary is newer than the version that last ran — i.e. the
/// user just installed an update.
fn donation_version_to_offer(current: &str, last_run: &str) -> Option<String> {
    if is_newer(current, last_run) {
        Some(current.to_string())
    } else {
        None
    }
}

/// Write the current version into `LastRunVersion`. Called on every
/// GUI launch, after [`should_show_donation`] has read the old value,
/// so the prompt fires on the first launch after an update and not
/// again until the next one.
pub fn record_run_version() {
    if let Some(key) = open_or_create_key() {
        let _ = key.set_value("LastRunVersion", &current_version().to_string());
    }
}

pub fn record_donation_skip() {
    if let Some(key) = open_or_create_key() {
        let count = read_dword(&key, "DonationSkipCount").unwrap_or(0);
        let _ = key.set_value("DonationSkipCount", &(count + 1));
    }
}

pub fn dismiss_donation() {
    if let Some(key) = open_or_create_key() {
        let _ = key.set_value("DonationDismissed", &1u32);
    }
}

// ── open URL in default browser ──────────────────────────────────

pub fn open_url(url: &str) {
    // CREATE_NO_WINDOW (0x0800_0000) prevents a visible cmd flash.
    let _ = std::process::Command::new("cmd")
        .args(["/c", "start", "", url])
        .creation_flags(0x0800_0000)
        .spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_version_basic() {
        assert_eq!(parse_version("1.2.3"), Some((1, 2, 3)));
        assert_eq!(parse_version("v0.2.0"), Some((0, 2, 0)));
        assert_eq!(parse_version("10.20.30"), Some((10, 20, 30)));
    }

    #[test]
    fn parse_version_ignores_suffix() {
        assert_eq!(parse_version("0.12.0-pink.2.3"), Some((0, 12, 0)));
        assert_eq!(parse_version("1.2.3+build.5"), Some((1, 2, 3)));
    }

    #[test]
    fn parse_version_invalid() {
        assert_eq!(parse_version(""), None);
        assert_eq!(parse_version("1.2"), None);
        assert_eq!(parse_version("abc"), None);
    }

    #[test]
    fn is_newer_works() {
        assert!(is_newer("0.3.0", "0.2.0"));
        assert!(is_newer("1.0.0", "0.99.99"));
        assert!(!is_newer("0.2.0", "0.2.0"));
        assert!(!is_newer("0.1.0", "0.2.0"));
    }

    #[test]
    fn donation_offered_only_after_an_update() {
        // Just updated: running binary is newer than the last run.
        assert_eq!(
            donation_version_to_offer("0.8.0", "0.7.2"),
            Some("0.8.0".to_string())
        );
        // Normal launch, no update since the last run.
        assert_eq!(donation_version_to_offer("0.8.0", "0.8.0"), None);
        // Downgrade must not trigger the prompt either.
        assert_eq!(donation_version_to_offer("0.7.2", "0.8.0"), None);
        // Pre-release tags compare by their numeric core.
        assert_eq!(
            donation_version_to_offer("0.12.0-pink.2.3", "0.11.0"),
            Some("0.12.0-pink.2.3".to_string())
        );
        assert_eq!(donation_version_to_offer("0.12.0-pink.2.3", "0.12.0"), None);
    }
}
