//! A test of the SIGINT handler `signal_util::install_ctrlc_handler`
//! installs: the signal sets the interrupted flag instead of ending the
//! process.  The test raises the signal in-process through the C library's
//! `raise`, so it needs no external `kill` program.

use super::signal_util;
use std::time::{Duration, Instant};

#[cfg(unix)]
extern "C" {
    /// C standard `raise(3)`: `int raise(int)`.
    fn raise(signum: signal_util::LibcSigNum) -> signal_util::LibcSigNum;
}

#[cfg(unix)]
#[test]
fn sigint_sets_the_interrupted_flag() {
    signal_util::clear_interrupt();
    signal_util::install_ctrlc_handler();
    // SAFETY: `raise` is declared above with the C prototype of
    // `raise(3)`: `int raise(int)`. `SIGINT` is the signal the handler
    // installed above is registered for. `raise` delivers the signal to the
    // calling thread and returns after the handler has run; the handler is
    // async-signal-safe (one store to a static `AtomicBool`).
    let status = unsafe { raise(signal_util::SIGINT) };
    assert_eq!(status, 0, "raise(SIGINT) succeeds");
    let deadline = Instant::now() + Duration::from_secs(10);
    while !signal_util::was_interrupted() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(signal_util::was_interrupted());
    signal_util::clear_interrupt();
}
