//! Clipboard ownership for copied secrets (security rule: Rust owns the clipboard).
//!
//! Three guarantees the old fire-and-forget timer did not give:
//! - Only the most recent copy's timer may clear: copying a username and then a
//!   password must not wipe the password when the username's timer fires.
//! - The clipboard is cleared only while it still holds what VaultX put there, so
//!   text the user copied from another app afterwards is never destroyed.
//! - Locking (manual or auto) clears a secret VaultX copied, instead of leaving it
//!   on the clipboard until the timer runs out.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use zeroize::Zeroizing;

/// Bumped on every copy and on lock; a pending timer only acts if it still matches.
static GENERATION: AtomicU64 = AtomicU64::new(0);
/// The value VaultX last wrote, kept only to recognise it on the clipboard.
static LAST_COPIED: Mutex<Option<Zeroizing<String>>> = Mutex::new(None);

/// Timeout to apply: an explicit request wins, otherwise the user's
/// `clipboard_clear_seconds` setting. `None` means never clear (setting `-1`).
pub fn resolve_timeout(requested_ms: Option<u64>, setting_seconds: i64) -> Option<Duration> {
    match requested_ms {
        Some(ms) => Some(Duration::from_millis(ms)),
        None if setting_seconds < 0 => None,
        None => Some(Duration::from_secs(setting_seconds as u64)),
    }
}

/// Whether the clipboard currently holds exactly what VaultX copied.
pub fn holds_our_value(current: Option<&str>, copied: Option<&str>) -> bool {
    matches!((current, copied), (Some(c), Some(v)) if c == v)
}

/// Record a new copy; returns the generation its clear timer must match.
pub fn mark_copied(value: &str) -> u64 {
    if let Ok(mut last) = LAST_COPIED.lock() {
        *last = Some(Zeroizing::new(value.to_string()));
    }
    GENERATION.fetch_add(1, Ordering::SeqCst) + 1
}

/// Whether `generation` is still the latest copy (no newer copy, no lock since).
pub fn is_current(generation: u64) -> bool {
    GENERATION.load(Ordering::SeqCst) == generation
}

/// Invalidate pending timers and forget the remembered value.
fn forget() -> Option<Zeroizing<String>> {
    GENERATION.fetch_add(1, Ordering::SeqCst);
    LAST_COPIED.lock().ok().and_then(|mut last| last.take())
}

/// Clear the system clipboard if it still holds the value VaultX copied.
/// Returns true when it cleared something.
fn clear_system_if_ours(copied: Option<&str>) -> bool {
    let Ok(mut cb) = arboard::Clipboard::new() else {
        return false;
    };
    let current = cb.get_text().ok().map(Zeroizing::new);
    if holds_our_value(current.as_deref().map(String::as_str), copied) {
        return cb.set_text("").is_ok();
    }
    false
}

/// Timer path: clear only if this copy is still the latest one and still on the clipboard.
pub fn clear_after_timeout(generation: u64) -> bool {
    if !is_current(generation) {
        return false;
    }
    let copied = forget();
    clear_system_if_ours(copied.as_deref().map(String::as_str))
}

/// Lock path: drop any pending timer and clear a secret VaultX left on the clipboard.
pub fn clear_on_lock() -> bool {
    let copied = forget();
    if copied.is_none() {
        return false;
    }
    clear_system_if_ours(copied.as_deref().map(String::as_str))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_timeout_wins_over_setting() {
        assert_eq!(resolve_timeout(Some(5_000), 30), Some(Duration::from_millis(5_000)));
    }

    #[test]
    fn setting_is_used_when_caller_gives_none() {
        // The frontend never passes a timeout, so the user's setting must apply.
        assert_eq!(resolve_timeout(None, 90), Some(Duration::from_secs(90)));
        assert_eq!(resolve_timeout(None, -1), None);
    }

    #[test]
    fn only_our_value_is_cleared() {
        assert!(holds_our_value(Some("s3cret"), Some("s3cret")));
        assert!(!holds_our_value(Some("text from another app"), Some("s3cret")));
        assert!(!holds_our_value(None, Some("s3cret")));
        assert!(!holds_our_value(Some("s3cret"), None));
    }

    #[test]
    fn a_newer_copy_or_a_lock_invalidates_older_timers() {
        let first = mark_copied("username");
        let second = mark_copied("password");
        assert!(!is_current(first), "the username timer must not clear the password");
        assert!(is_current(second));
        let _ = forget(); // what lock does
        assert!(!is_current(second));
    }
}
