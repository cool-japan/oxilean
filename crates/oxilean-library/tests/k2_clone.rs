//! Gate G-K2-CLONE (wave E1, decision K2.f): a clone of a `FileEnv` costs
//! the same whatever the file has declared. 10,000 clones of an environment
//! with 1,000 overlay constants and 10,000 clones of one with 10,000 are
//! counted by a counting allocator: the count per clone must not grow.
//! Planted fault: a clone that rebuilds the overlay
//! (`FileEnv::clone_rebuilding_overlay`), whose count grows with it.
//!
//! This file holds one test, so that no other test of the binary allocates
//! while it counts. The counting allocator is the only `unsafe` code: it
//! forwards every call unchanged to the system allocator.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicU64, Ordering};

use oxilean_kernel::{
    AxiomVal, ConstantInfo, ConstantVal, Expr, KernelEnv, KernelEnvMut, Level, Name,
};
use oxilean_library::env::FileEnv;

static ALLOCATIONS: AtomicU64 = AtomicU64::new(0);

/// The system allocator, counting the calls that allocate.
struct Counting;

// SAFETY: every method forwards its arguments unchanged to `System`, which
// upholds the contract of `GlobalAlloc`; the counter is an atomic and does
// not allocate.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
        // SAFETY: the caller's contract is passed on unchanged.
        unsafe { System.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
        // SAFETY: the caller's contract is passed on unchanged.
        unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
        // SAFETY: the caller's contract is passed on unchanged.
        unsafe { System.realloc(ptr, layout, new_size) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: the caller's contract is passed on unchanged.
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

/// An environment without imports whose overlay holds `n` checked axioms.
fn env_with(n: u64) -> FileEnv {
    let mut env = FileEnv::empty();
    for i in 0..n {
        let ci = ConstantInfo::Axiom(AxiomVal {
            common: ConstantVal {
                name: Name::str("k2").append_num(i),
                level_params: vec![],
                ty: Expr::Sort(Level::zero()),
            },
            is_unsafe: false,
        });
        let checked = oxilean_kernel::check::check(&env, ci).expect("check");
        env.add_checked(checked).expect("add");
    }
    assert_eq!(env.local_len() as u64, n);
    env
}

/// The allocations of `clones` clones of `env`, all alive at once: the
/// least of three counts (the test harness's own thread may allocate).
fn allocations(clones: usize, env: &FileEnv, clone: impl Fn(&FileEnv) -> FileEnv) -> u64 {
    let mut least = u64::MAX;
    for _ in 0..3 {
        let mut kept: Vec<FileEnv> = Vec::with_capacity(clones);
        let before = ALLOCATIONS.load(Ordering::SeqCst);
        for _ in 0..clones {
            kept.push(clone(env));
        }
        let after = ALLOCATIONS.load(Ordering::SeqCst);
        assert_eq!(kept.len(), clones);
        drop(kept);
        least = least.min(after - before);
    }
    least
}

#[test]
fn g_k2_clone() {
    const CLONES: usize = 10_000;
    let small = env_with(1_000);
    let large = env_with(10_000);
    let a_small = allocations(CLONES, &small, FileEnv::clone);
    let a_large = allocations(CLONES, &large, FileEnv::clone);
    println!(
        "G-K2-CLONE: {CLONES} clones allocate {a_small} times with 1,000 overlay constants, \
         {a_large} times with 10,000 ({:.4} and {:.4} per clone)",
        a_small as f64 / CLONES as f64,
        a_large as f64 / CLONES as f64
    );
    assert_eq!(
        a_small, a_large,
        "the cost of a clone grows with the overlay"
    );
    assert!(
        a_small <= 2 * CLONES as u64,
        "a clone allocates more than twice"
    );
    // a clone is a snapshot: what one adds, the other does not see
    let mut clone = large.clone();
    let extra = Name::str("k2").append_str("extra");
    let ci = ConstantInfo::Axiom(AxiomVal {
        common: ConstantVal {
            name: extra.clone(),
            level_params: vec![],
            ty: Expr::Sort(Level::zero()),
        },
        is_unsafe: false,
    });
    let checked = oxilean_kernel::check::check(&clone, ci).expect("check");
    clone.add_checked(checked).expect("add");
    assert!(clone.contains(&extra) && !large.contains(&extra));
    assert_eq!(clone.local_len(), large.local_len() + 1);

    // planted fault: a clone that rebuilds the overlay
    const PLANTED_CLONES: usize = 20;
    let p_small = allocations(PLANTED_CLONES, &small, FileEnv::clone_rebuilding_overlay);
    let p_large = allocations(PLANTED_CLONES, &large, FileEnv::clone_rebuilding_overlay);
    println!(
        "G-K2-CLONE planted (overlay rebuilt): {PLANTED_CLONES} clones allocate {p_small} times \
         with 1,000 overlay constants, {p_large} times with 10,000 ({} and {} per clone)",
        p_small / PLANTED_CLONES as u64,
        p_large / PLANTED_CLONES as u64
    );
    assert!(p_small / PLANTED_CLONES as u64 >= 1_000);
    assert!(p_large / PLANTED_CLONES as u64 >= 10_000);
    assert_ne!(p_small, p_large, "the planted fault is not caught");
}
