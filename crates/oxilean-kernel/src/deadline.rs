//! Per-declaration wall-clock deadline (M4 hardening).
//!
//! The deterministic per-declaration [`fuel`] bounds *node
//! construction*, which caps the memory and time of any declaration whose cost
//! shows up as newly-built `Expr` material. But the Mathlib `CategoryTheory`
//! corpus exposed a reduction/def-eq loop that makes progress WITHOUT
//! constructing nodes (e.g. re-deriving the same universe/def-eq obligations),
//! so it never exhausts fuel and runs unboundedly — a single declaration
//! (`CategoryTheory.FreeBicategory`…) pinned one core at 100 % indefinitely.
//!
//! This module adds a thread-local **wall-clock** deadline as a backstop.
//! [`is_expired`](crate::deadline::is_expired) is OR-ed into [`fuel::is_exhausted`],
//! so every place where the kernel stops on fuel exhaustion — `whnf`
//! returns its input, `is_def_eq` decides syntactically, `infer_type` aborts —
//! ALSO honours the deadline, and so does the comparison of universe levels,
//! which answers `false`. Those are cut answers, not verdicts: no check is
//! accepted after the deadline has passed ([`fuel::is_spent`]), and the caller
//! reports the declaration as a NAMED resource limit instead of hanging.
//!
//! ## Determinism caveat
//!
//! Unlike fuel (a node count), a wall-clock deadline is machine- and
//! load-dependent: WHICH declarations hit it varies with hardware. That is the
//! price of bounding computations the deterministic meter cannot see, and it is
//! disclosed wherever the time budget is set. The replay reports a
//! declaration whose time was over when its check ended as a named
//! `unsupported`, neither accepted nor rejected, whether the kernel had
//! looked at the clock or not and whatever it answered. (Through 0.1.7
//! this was not so: a cut comparison of levels could let data out of a proof,
//! and the declaration was reported checked; see the CHANGELOG, 0.1.8.)
//!
//! A deadline belongs to the thread and stays armed after the unit of work it
//! was set for. Whoever uses the kernel on that thread afterwards sets a new
//! one or none ([`set_deadline`](crate::deadline::set_deadline)); under an old
//! one everything is refused.
//!
//! The default is *no deadline* ([`set_deadline`](crate::deadline::set_deadline)`(None)`): plain kernel users
//! (tests, embedders) are unaffected unless they opt in.

use crate::wall_clock::Instant;
use core::time::Duration;
use std::cell::Cell;

thread_local! {
    /// When the current unit of work started (`None` = no deadline).
    static START: Cell<Option<Instant>> = const { Cell::new(None) };
    /// The wall-clock budget for the current unit of work.
    static BUDGET: Cell<Duration> = const { Cell::new(Duration::ZERO) };
    /// Latched expiry flag (set once the budget is first observed exceeded).
    static EXPIRED: Cell<bool> = const { Cell::new(false) };
    /// Call counter, so the clock is only sampled every `CHECK_MASK + 1` calls.
    static TICK: Cell<u32> = const { Cell::new(0) };
}

/// Sample the clock only every 1024 [`is_expired`](crate::deadline::is_expired) calls. The hot reduction
/// loops call it once per step, so the amortised cost is ~one `Instant::now`
/// per 1024 steps while a runaway loop is still cut off within 1024 steps of
/// the deadline.
const CHECK_MASK: u32 = 0x3FF;

/// Reset the deadline for a new unit of work (typically: one declaration).
///
/// `Some(budget)` arms a wall-clock budget starting now; `None` disarms it.
/// Both clear the expiry latch and the sampling counter.
pub fn set_deadline(budget: Option<Duration>) {
    match budget {
        Some(b) => {
            START.with(|s| s.set(Some(Instant::now())));
            BUDGET.with(|d| d.set(b));
        }
        None => START.with(|s| s.set(None)),
    }
    EXPIRED.with(|e| e.set(false));
    TICK.with(|t| t.set(0));
}

/// The thread's deadline, set aside until this is dropped: no deadline is
/// armed in the meantime, and the one that was gets the time back that has
/// passed ([`fuel::aside`](crate::fuel)).
pub(crate) struct Suspended {
    /// The start of the deadline, if one is armed, and the moment it was set
    /// aside. Without one the clock is not read.
    start: Option<(Instant, Instant)>,
    expired: bool,
    tick: u32,
}

impl Suspended {
    pub(crate) fn new() -> Self {
        Self {
            start: START
                .with(|s| s.replace(None))
                .map(|start| (start, Instant::now())),
            expired: EXPIRED.with(|e| e.replace(false)),
            tick: TICK.with(|t| t.replace(0)),
        }
    }
}

impl Drop for Suspended {
    fn drop(&mut self) {
        let start = self.start.map(|(start, since)| start + since.elapsed());
        START.with(|s| s.set(start));
        EXPIRED.with(|e| e.set(self.expired));
        TICK.with(|t| t.set(self.tick));
    }
}

/// Whether the current thread's wall-clock budget has been exceeded since the
/// last [`set_deadline`]. Latches on the first observed expiry. The clock is
/// sampled only periodically (see `CHECK_MASK`) to keep hot-loop cost
/// negligible; with no deadline armed it is a single `Cell` read.
#[inline]
#[must_use]
pub fn is_expired() -> bool {
    if EXPIRED.with(|e| e.get()) {
        return true;
    }
    let tick = TICK.with(|t| {
        let v = t.get().wrapping_add(1);
        t.set(v);
        v
    });
    if tick & CHECK_MASK != 0 {
        return false;
    }
    START.with(|s| {
        if let Some(start) = s.get() {
            if start.elapsed() >= BUDGET.with(|d| d.get()) {
                EXPIRED.with(|e| e.set(true));
                return true;
            }
        }
        false
    })
}

/// Read the clock now, whatever the sampling of [`is_expired`] would do, and
/// latch an expiry. For a question asked a few times per unit of work: the
/// last one before a declaration is accepted, and the one after a failure
/// ([`is_spent`](crate::fuel::is_spent)).
#[must_use]
pub fn expire_if_due() -> bool {
    if EXPIRED.with(|e| e.get()) {
        return true;
    }
    let due = START
        .with(|s| s.get())
        .is_some_and(|start| start.elapsed() >= BUDGET.with(|d| d.get()));
    if due {
        EXPIRED.with(|e| e.set(true));
    }
    due
}

/// Whether a wall-clock budget is armed for the current unit of work (whether
/// or not it has expired).
#[inline]
#[must_use]
pub fn is_armed() -> bool {
    START.with(|s| s.get().is_some())
}

/// Whether the deadline latched at any point since the last [`set_deadline`]
/// (without sampling the clock). Used by callers to attribute a degraded
/// verdict to the time budget.
#[must_use]
pub fn was_expired() -> bool {
    EXPIRED.with(|e| e.get())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_deadline_never_expires() {
        set_deadline(None);
        for _ in 0..10_000 {
            assert!(!is_expired());
        }
        assert!(!was_expired());
    }

    #[test]
    fn zero_budget_expires_and_latches() {
        set_deadline(Some(Duration::ZERO));
        // The clock is sampled every 1024 calls; drive past one sample.
        let mut fired = false;
        for _ in 0..2048 {
            if is_expired() {
                fired = true;
                break;
            }
        }
        assert!(
            fired,
            "a zero budget must expire within one sample interval"
        );
        assert!(was_expired(), "expiry latches");
        // Latch persists and short-circuits without sampling.
        assert!(is_expired());
        // Re-arming clears the latch.
        set_deadline(None);
        assert!(!was_expired());
    }

    /// The time that passes while a deadline is set aside is not taken from
    /// it: its start moves on by as much.
    #[test]
    fn a_deadline_set_aside_gets_the_time_back() {
        let start = || START.with(|s| s.get()).expect("a deadline is armed");
        let pause = Duration::from_millis(20);
        set_deadline(Some(Duration::from_secs(3600)));
        let before = start();
        let held = Suspended::new();
        assert!(!is_armed(), "none is armed in the meantime");
        std::thread::sleep(pause);
        drop(held);
        let after = start();
        set_deadline(None);
        assert!(after.duration_since(before) >= pause);
    }
}
