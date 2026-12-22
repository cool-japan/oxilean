//! Tests of the layered environment that need the crate's own test hook
//! (gate G-K2-CORRUPT, wave E1, decision K2.f: a decode failure injected
//! after validation makes the checker's error carry the storage cause). The
//! other K2 gates are integration tests (`tests/k2_env.rs`,
//! `tests/k2_clone.rs`).

use std::path::PathBuf;
use std::sync::Arc;

use oxilean_kernel::{AxiomVal, ConstantInfo, ConstantVal, Expr, KernelEnv, KernelError, Name};

use crate::build::{build_here, BuildOptions, CHECK_STACK_BYTES};
use crate::closure::Header;
use crate::dump::DumpDir;
use crate::error::LibraryError;
use crate::loader::{module_of_text, Library};

use super::LibrarySession;

const PACK: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/testdata/init-closure.pack.zst"
);

/// Unpack the checked-in closure into a fresh directory below the system
/// temp directory.
fn unpack(tag: &str) -> PathBuf {
    let z = std::fs::read(PACK).expect("read the pack");
    let raw = oxiarc_zstd::decompress(&z).expect("decompress the pack");
    let dir = std::env::temp_dir().join(format!("oxilean-k2-unit-{tag}-{}", std::process::id()));
    if dir.exists() {
        std::fs::remove_dir_all(&dir).expect("clear temp dir");
    }
    std::fs::create_dir_all(&dir).expect("create temp dir");
    let header = b"OXLIBPACK1\n";
    assert!(raw.starts_with(header), "pack magic");
    let mut rest = &raw[header.len()..];
    while !rest.is_empty() {
        let nl = rest.iter().position(|&b| b == b'\n').expect("path line");
        let path = std::str::from_utf8(&rest[..nl])
            .expect("utf-8 path")
            .to_string();
        rest = &rest[nl + 1..];
        let nl = rest.iter().position(|&b| b == b'\n').expect("length line");
        let len: usize = std::str::from_utf8(&rest[..nl])
            .expect("utf-8 length")
            .parse()
            .expect("length");
        rest = &rest[nl + 1..];
        let target = dir.join(&path);
        if let Some(p) = target.parent() {
            std::fs::create_dir_all(p).expect("create parent");
        }
        std::fs::write(&target, &rest[..len]).expect("write file");
        rest = &rest[len..];
    }
    dir
}

/// An axiom whose type is the constant `ty`.
fn axiom_of(name: &str, ty: &Name) -> ConstantInfo {
    ConstantInfo::Axiom(AxiomVal {
        common: ConstantVal {
            name: Name::str(name),
            level_params: vec![],
            ty: Expr::Const(ty.clone(), vec![]),
        },
        is_unsafe: false,
    })
}

fn decode_failure_after_validation() {
    let dump = unpack("latch");
    let cache = dump.join("cache");
    let out = build_here(
        &DumpDir::open(&dump).expect("dump"),
        &cache,
        &BuildOptions {
            expected_verified: Some(1576),
            keep_env: false,
            write_version: None,
            expected_overrides: None,
        },
    )
    .expect("the closure builds");
    let library = Arc::new(Library::open(&cache, Some(&out.report.pin)).expect("open"));
    let session = LibrarySession::new(vec![library]).expect("session");
    let header = Header::non_module(&[module_of_text("Init.Prelude")]);
    let env = session.file_env(&header).expect("a validated base");
    let base = Arc::clone(env.base());
    assert!(base.modules().iter().all(|(p, _)| p.is_validated()));

    // a healthy base: the checker reads `Nat` through it
    let nat = Name::str("Nat");
    assert!(oxilean_kernel::check::check(&env, axiom_of("k2.a", &nat)).is_ok());
    assert_eq!(env.storage_failure(), None);

    // a constant of the base that no lookup has decoded yet
    let mut names: Vec<&Name> = base.names().collect();
    names.sort_by_key(ToString::to_string);
    let undecoded = names
        .into_iter()
        .find(|n| {
            base.served_row(n)
                .and_then(|r| base.part_of(r))
                .is_some_and(|(p, s)| p.decoded(s).is_none())
        })
        .expect("a constant not decoded yet")
        .clone();

    // the decoder fails from now on, as a defect met after validation would
    let cause = "planted: expression 7: name index 99 out of range";
    for (part, _) in base.modules() {
        part.plant_decode_failure(cause);
    }
    // what was decoded stays served
    assert!(env.find(&nat).is_some());
    assert_eq!(env.storage_failure(), None);
    // the lookup answers none, the base keeps the cause ...
    assert!(env.contains(&undecoded));
    assert!(env.find(&undecoded).is_none());
    let latched = env.storage_failure().expect("the cause is kept");
    assert!(
        latched.contains(cause) && latched.contains("Init.Prelude"),
        "{latched}"
    );
    assert!(matches!(
        base.check_storage(),
        Err(LibraryError::Storage(ref m)) if m.contains(cause)
    ));
    // ... a clone of the environment has the same base, so the same cause ...
    assert_eq!(env.clone().storage_failure().as_deref(), Some(&*latched));
    // ... and the checker reports it in place of an unknown constant
    match oxilean_kernel::check::check(&env, axiom_of("k2.b", &undecoded)) {
        Err(KernelError::Other(msg)) => assert!(
            msg.contains("environment storage failure") && msg.contains(cause),
            "{msg}"
        ),
        other => panic!("expected the storage cause, got {other:?}"),
    }
    // ... and it accepts nothing over this environment any more, also not a
    // declaration whose constants are all served: it cannot tell what else is
    // missing
    match oxilean_kernel::check::check(&env, axiom_of("k2.c", &nat)) {
        Err(KernelError::Other(msg)) => assert!(
            msg.contains("environment storage failure") && msg.contains(cause),
            "{msg}"
        ),
        other => panic!("accepted over a storage failure: {other:?}"),
    }
    // a name the base does not have is still an unknown constant only when
    // nothing failed: with a failure latched the checker reports the cause
    assert!(base.decode_all().is_err());
    std::fs::remove_dir_all(&dump).ok();
}

/// G-K2-CORRUPT, second half: a decode failure injected after validation.
#[test]
fn a_decode_failure_after_validation_reaches_the_checker() {
    std::thread::Builder::new()
        .stack_size(CHECK_STACK_BYTES)
        .spawn(decode_failure_after_validation)
        .expect("spawn")
        .join()
        .expect("join");
}
