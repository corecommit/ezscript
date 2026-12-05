//! Build the runtime staticlib into OUT_DIR and expose its path via
//! IRR_RT_STATICLIB so `object.rs` can `include_bytes!` it into the
//! `ir` binary. This keeps `ir build` self-contained: no external
//! library needs to be installed to link compiled programs.
//!
//! Rebuild policy: runs when ir-rt sources change (cargo tracks the
//! rerun-if-changed directives).

use std::path::PathBuf;
use std::process::Command;

fn main() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let ws = manifest.parent().unwrap().to_path_buf();

    println!("cargo:rerun-if-changed={}", ws.join("crates/ir-rt/src").display());
    println!("cargo:rerun-if-changed={}", ws.join("crates/ir-rt/Cargo.toml").display());

    // Build ir-rt as a staticlib (release for speed; semantics are
    // identical — the runtime is not performance-critical, the
    // generated code is).
    let status = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()))
        .args(["build", "-p", "ir-rt", "--release", "--target-dir"])
        .arg(ws.join("target/rt-build"))
        .current_dir(&ws)
        .status()
        .expect("failed to spawn cargo for ir-rt");
    if !status.success() {
        panic!("cargo build -p ir-rt (staticlib) failed");
    }

    // locate the produced libir_rt.a
    let host = host_triple();
    let candidates = [
        ws.join(format!("target/rt-build/{host}/release/libir_rt.a")),
        ws.join("target/rt-build/release/libir_rt.a"),
    ];
    let lib = candidates
        .iter()
        .find(|p| p.exists())
        .unwrap_or_else(|| panic!("libir_rt.a not found after building ir-rt"));

    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("libir_rt.a");
    std::fs::copy(lib, &out).expect("copy libir_rt.a into OUT_DIR");

    println!("cargo:rustc-env=IRR_RT_STATICLIB={}", out.display());
}

fn host_triple() -> String {
    // ask rustc for the host triple (cargo does not expose it directly)
    let out = Command::new(std::env::var("RUSTC").unwrap_or_else(|_| "rustc".into()))
        .arg("-vV")
        .output()
        .expect("rustc -vV");
    let text = String::from_utf8_lossy(&out.stdout);
    for line in text.lines() {
        if let Some(t) = line.strip_prefix("host: ") {
            return t.trim().to_string();
        }
    }
    String::new()
}
