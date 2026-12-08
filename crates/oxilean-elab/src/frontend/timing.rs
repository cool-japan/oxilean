//! Wall-clock timing that is safe on every target.
//!
//! `std::time::Instant::now()` panics on `wasm32-unknown-unknown` (there is no clock in `std`
//! there), so on that target a [`Stopwatch`] never starts and every elapsed time is `None`.

use std::time::Duration;

/// A running stopwatch, or none.
#[derive(Clone, Copy, Debug)]
pub struct Stopwatch {
    #[cfg(not(target_arch = "wasm32"))]
    started: Option<std::time::Instant>,
}

impl Stopwatch {
    /// Starts a stopwatch when `enabled` (and the target has a clock).
    pub fn start(enabled: bool) -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        {
            Self {
                started: enabled.then(std::time::Instant::now),
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = enabled;
            Self {}
        }
    }

    /// Time since the start, or `None` when the stopwatch did not start.
    pub fn elapsed(&self) -> Option<Duration> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.started.map(|s| s.elapsed())
        }
        #[cfg(target_arch = "wasm32")]
        {
            None
        }
    }
}
