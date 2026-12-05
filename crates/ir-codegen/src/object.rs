//! Object-file production and linking (Phase 5).
//!
//! `build_object` compiles a checked [`MirProgram`] into an ELF
//! object via `cranelift-object`'s `ObjectModule`; `link` turns it
//! into a standalone executable with the system compiler driver
//! (`cc`), linking:
//!
//! - the generated object (`prog.o`),
//! - the runtime static library `libir_rt.a` (embedded in the `ir`
//!   binary at build time and materialized next to the output),
//! - `libc` (the runtime's malloc/free and stdio).
//!
//! The default `cc` is used; `IRR_CC` overrides. Windows (`clang.exe`
//! via the `xwin` story) is documented in ARCHITECTURE §8 but not
//! exercised in CI here (Linux-only environment — stated plainly).

use crate::compile::{compile_program, CodegenOptions};
use cranelift::codegen::settings::{self, Configurable};
use cranelift_module::Module;
use ir_mir::MirProgram;
use std::io::Write;

/// Where the artifacts land.
pub struct BuildPaths {
    /// Final executable.
    pub exe: std::path::PathBuf,
    /// Kept object file (for `--emit=obj` / debugging).
    pub obj: std::path::PathBuf,
}

/// Compile `mir` + `source` to an object file at `obj_path`.
pub fn build_object(
    mir: &MirProgram,
    source: &str,
    obj_path: &std::path::Path,
    release: bool,
) -> Result<(), String> {
    // ISA settings: opt_level by profile; deterministic code.
    let mut flags = settings::builder();
    flags
        .set("opt_level", if release { "speed" } else { "none" })
        .map_err(|e| e.to_string())?;
    // bounds/overflow checks are explicit calls in our MIR lowering —
    // they are never optimized away by the backend; that is the
    // checked semantics, kept in both profiles (SPEC §8.1).
    let isa_builder = cranelift::native::builder()
        .map_err(|e| format!("native target not supported: {e}"))?;
    let isa = isa_builder
        .finish(settings::Flags::new(flags))
        .map_err(|e| e.to_string())?;

    let builder = cranelift_object::ObjectBuilder::new(
        isa,
        "iridium",
        cranelift_module::default_libcall_names(),
    )
    .map_err(|e| format!("object builder failed: {e}"))?;
    let mut module = cranelift_object::ObjectModule::new(builder);
    let _sites = compile_program(&mut module, mir, source, &CodegenOptions { release });

    let obj = module
        .finish()
        .emit()
        .map_err(|e| format!("object emission failed: {e}"))?;
    let mut f = std::fs::File::create(obj_path).map_err(|e| e.to_string())?;
    f.write_all(&obj).map_err(|e| e.to_string())?;
    Ok(())
}

/// Materialize `libir_rt.a` next to the output (embedded at `ir`
/// build time via include_bytes! of the workspace's staticlib), then
/// link: `cc prog.o libir_rt.a -o exe`.
pub fn link(obj_path: &std::path::Path, exe_path: &std::path::Path) -> Result<(), String> {
    let dir = exe_path
        .parent()
        .ok_or_else(|| "output has no parent dir".to_string())?
        .to_path_buf();

    // libir_rt.a: embedded in the ir binary (built by scripts/rt.sh or
    // cargo build -p ir-rt; see ARCHITECTURE §8.3). Written to a temp
    // path next to the output.
    // Unique per-link runtime static library path: concurrent `ir
    // build`s (e.g. the differential suite) must not race on one
    // libir_rt.a. The .a is identical every time; only the name is
    // unique (pid + output name).
    let stem = exe_path
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "out".into());
    let rt_a = dir.join(format!(".libir_rt_{}_{stem}.a", std::process::id()));
    std::fs::write(&rt_a, include_bytes!(env!("IRR_RT_STATICLIB")))
        .map_err(|e| format!("cannot write {}: {e}", rt_a.display()))?;

    let cc = std::env::var("IRR_CC").unwrap_or_else(|_| "cc".to_string());
    let out = std::process::Command::new(&cc)
        .arg(obj_path)
        .arg(&rt_a)
        .arg("-lm")
        .arg("-lpthread")
        .arg("-o")
        .arg(exe_path)
        .output()
        .map_err(|e| format!("failed to run {cc}: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "link failed:\n{}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    // keep the .a for inspection? remove to keep the tree clean
    let _ = std::fs::remove_file(&rt_a);
    Ok(())
}

/// Full pipeline: object + link. Returns the paths.
pub fn build(
    mir: &MirProgram,
    source: &str,
    out_dir: &std::path::Path,
    name: &str,
    release: bool,
) -> Result<BuildPaths, String> {
    std::fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    let obj = out_dir.join(format!("{name}.o"));
    let exe = out_dir.join(name);
    build_object(mir, source, &obj, release)?;
    link(&obj, &exe)?;
    Ok(BuildPaths { exe, obj })
}
