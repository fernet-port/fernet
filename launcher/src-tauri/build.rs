use std::{env, fs, path::PathBuf};

include!("../../crates/larp-gpu/src/retired_shaders.rs");

/// The guarded variant shipped beside the release shaders (pcsetup.rs).
const SHADOW_OD: &str = "nvidia-od/191ecaed66eea3b1.compute.dxil";
/// The shader pack FERNET's releases ship (CI's DXC), for builds without
/// the compiled pack beside them (a launcher built alone). VODKA pins its
/// own; FERNET's DXC writes other bytes from the same sources.
const PINNED_PACK: &str = "653ab49e291eaa5ffccf45d8e9b4427c96fe538213d1ea7c880fe4663272ff88";

/// Embeds the fingerprint of the shader pack this release ships (the same
/// digest as pcsetup.rs's `shader_fingerprint`: the sorted names, each with
/// a NUL and its SHA-256), from the compiled pack the engine build left in
/// target/shader-replace; the pinned one when it is not there or not whole.
fn emit_shader_pack(release: &[String]) {
    use sha2::{Digest, Sha256};
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let dir = manifest_dir.join("../../target/shader-replace");
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut names: Vec<&str> = release.iter().map(String::as_str).chain([SHADOW_OD]).collect();
    names.sort_unstable();
    names.dedup();
    let mut pack = Sha256::new();
    let mut whole = true;
    for name in &names {
        match fs::read(dir.join(name)) {
            Ok(bytes) if !bytes.is_empty() => {
                pack.update(name.as_bytes());
                pack.update([0]);
                pack.update(Sha256::digest(&bytes));
            }
            _ => {
                whole = false;
                break;
            }
        }
    }
    let fingerprint = if whole { format!("{:x}", pack.finalize()) } else { PINNED_PACK.to_owned() };
    println!("cargo:rustc-env=FERNET_SHADER_PACK_SHA256={fingerprint}");
}

fn emit_shipped_shaders() -> Vec<String> {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let shaders_dir = manifest_dir.join("../../shaders/replace");
    println!("cargo:rerun-if-changed=../../crates/larp-gpu/src/retired_shaders.rs");
    println!("cargo:rerun-if-changed={}", shaders_dir.display());

    let mut names: Vec<String> = Vec::new();
    if let Ok(entries) = fs::read_dir(&shaders_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
                continue;
            };
            let shipped = match ext.to_ascii_lowercase().as_str() {
                "hlsl" => path.with_extension("dxil"),
                "views" | "interface" | "cbvs" | "srvs" | "tsrvs" | "tuavs" => path,
                _ => continue,
            };
            if let Some(name) = shipped.file_name().and_then(|n| n.to_str()) {
                names.push(name.to_ascii_lowercase());
            }
        }
    }
    names.sort();
    names.dedup();

    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let mut code = String::from("pub(crate) const SHIPPED_SHADERS: &[&str] = &[\n");
    for name in &names {
        code.push_str(&format!("    {name:?},\n"));
    }
    code.push_str("];\n");
    code.push_str("pub(crate) const RELEASE_SHADERS: &[&str] = &[\n");
    let mut release = Vec::new();
    for name in &names {
        if let Some((stem, _)) = name.rsplit_once('.') && !RETIRED.contains(&stem) {
            code.push_str(&format!("    {name:?},\n"));
            release.push(name.clone());
        }
    }
    code.push_str("];\n");
    fs::write(out_dir.join("shipped_shaders.rs"), code).unwrap();
    release
}

fn main() {
    println!("cargo:rerun-if-changed=icons/icon.ico");
    println!("cargo:rerun-if-changed=icons/icon.png");
    // Release identity checked by scripts/build-release.ps1 (see apps/larp/build.rs).
    println!("cargo:rerun-if-env-changed=VODKA_BUILD_ID");
    let id = env::var("VODKA_BUILD_ID").ok().filter(|v| !v.is_empty());
    println!("cargo:rustc-env=VODKA_BUILD_ID={}", id.as_deref().unwrap_or("dev"));
    println!("cargo:rerun-if-env-changed=VODKA_SOURCE_COMMIT");
    let commit = env::var("VODKA_SOURCE_COMMIT").unwrap_or_else(|_| "dev".into());
    println!("cargo:rustc-env=VODKA_SOURCE_COMMIT={commit}");
    let release = emit_shipped_shaders();
    emit_shader_pack(&release);
    tauri_build::build();
}
