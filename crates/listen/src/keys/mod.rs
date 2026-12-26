//! Watching the one key. Each platform reports the key going down and up,
//! another key pressed while it is down or while dictation runs, and Esc,
//! which it swallows while dictation runs so it does not also reach the
//! agent (where Esc interrupts it).

use crate::config::Key;
use anyhow::Result;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64};
use std::sync::mpsc::Sender;
use std::time::Instant;

mod macos;

/// What `woofer dictation on` says once dictation is on: which key to hold.
pub fn ready(key: Key) -> String {
    format!("dictation ready: hold {} to dictate", key.label())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyEvent {
    Down,
    Up,
    /// Another key went down while the key was down or dictation ran.
    Other,
    Escape,
}

/// Watches the key until dropped.
pub struct Listener {
    #[allow(dead_code)]
    inner: Box<dyn Send>,
}

/// Start watching `key`. `recording` says whether a dictation is running,
/// for Esc and other keys; every event goes to `tx` with the moment it
/// happened. Every key and click of the user's but the key is counted on
/// `touched`, as a dictation joins the last only while there are none
/// (`crate::fix`).
pub fn listen(
    key: Key,
    recording: Arc<AtomicBool>,
    touched: Arc<AtomicU64>,
    tx: Sender<(KeyEvent, Instant)>,
) -> Result<Listener> {
    macos::listen(key, recording, touched, tx).map(|inner| Listener {
        inner: Box::new(inner),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dictation_on_says_which_key_to_hold() {
        assert_eq!(
            ready(Key::RightShift),
            "dictation ready: hold Right Shift to dictate"
        );
    }
}
