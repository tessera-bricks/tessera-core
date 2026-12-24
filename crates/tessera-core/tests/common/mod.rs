//! Shared by the integration tests that read files outside the repository (the LDraw library and
//! the sample models).
//!
//! Those files are not in the repository, so a test that needs one cannot run without it. It must not
//! pass quietly in that case (a "green" run that checked nothing): it says what it skipped on stderr,
//! and with `TESSERA_REQUIRE_LDRAW=1` (what a full check should set) it fails instead.
#![allow(dead_code)]

use std::path::{Path, PathBuf};

/// The folder with the sample models and the LDraw library: `$TESSERA_LEGO_DIR`. When it is not set
/// the path does not exist, so the tests that need it are skipped (see [`skip`]).
pub fn lego_dir() -> PathBuf {
    std::env::var_os("TESSERA_LEGO_DIR").map(PathBuf::from).unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("tessera-test-resources-not-set"))
}

/// A file under [`lego_dir`] (`buildinginstructions.js/models/pyramid40.ldr`).
pub fn lego(p: &str) -> PathBuf {
    lego_dir().join(p)
}

/// The LDraw library: `$LDRAWDIR`, else `ldraw` under [`lego_dir`].
pub fn ldraw_dir() -> PathBuf {
    std::env::var_os("LDRAWDIR").map(PathBuf::from).unwrap_or_else(|| lego("ldraw"))
}

/// A test that cannot run because `what` is missing: fails when `TESSERA_REQUIRE_LDRAW` is set,
/// otherwise says so (stderr, shown with `--nocapture` or on failure) and lets the test return.
pub fn skip(what: &str) {
    if std::env::var_os("TESSERA_REQUIRE_LDRAW").is_some_and(|v| v != "0") {
        panic!("TESSERA_REQUIRE_LDRAW is set but {what} is missing (looked under {})", lego_dir().display());
    }
    eprintln!("SKIPPED: {what} is missing (set LDRAWDIR / TESSERA_LEGO_DIR to run this test)");
}
