//! Builds the spoof stub and embeds it (via `DGF_STUB_PATH`), then embeds the
//! icon, version info and manifest into the Windows executable.

use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-env-changed=DGF_STUB_PATH");
    println!("cargo:rerun-if-changed=Cargo.toml");
    let stub = match env::var_os("DGF_STUB_PATH") {
        Some(path) => PathBuf::from(path),
        None => build_stub(),
    };
    assert!(
        stub.is_file(),
        "stub executable not found at {}",
        stub.display()
    );
    println!("cargo:rustc-env=DGF_STUB_PATH={}", stub.display());

    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_resources();
    }
}

/// Builds `forger-stub` with the `stub` profile in a private target directory, so the
/// nested cargo never contends for the outer build's target-directory lock.
fn build_stub() -> PathBuf {
    let manifest_dir =
        PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let workspace = manifest_dir
        .ancestors()
        .nth(2)
        .expect("workspace root")
        .to_path_buf();
    let stub_crate = workspace.join("crates").join("forger-stub");
    println!(
        "cargo:rerun-if-changed={}",
        stub_crate.join("src").display()
    );
    println!(
        "cargo:rerun-if-changed={}",
        stub_crate.join("Cargo.toml").display()
    );

    let target_dir = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR")).join("stub-target");
    let cargo = env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let status = Command::new(cargo)
        .current_dir(&workspace)
        .args([
            "build",
            "--locked",
            "--package",
            "forger-stub",
            "--bin",
            "forger-stub",
            "--profile",
            "stub",
        ])
        .arg("--target-dir")
        .arg(&target_dir)
        // Outer-build settings that must not leak into the nested build.
        .env_remove("CARGO_TARGET_DIR")
        .env_remove("CARGO_ENCODED_RUSTFLAGS")
        .env_remove("RUSTC_WORKSPACE_WRAPPER")
        .env_remove("RUSTC_WRAPPER")
        .status()
        .expect("failed to run cargo for forger-stub");
    assert!(status.success(), "building forger-stub failed");
    target_dir.join("stub").join("forger-stub.exe")
}

fn embed_resources() {
    let assets = Path::new("assets");
    println!("cargo:rerun-if-changed=assets/app.ico");
    println!("cargo:rerun-if-changed=assets/app.manifest");
    let manifest = std::fs::read_to_string(assets.join("app.manifest")).expect("read app.manifest");
    let version = manifest_version();

    // The identity version carries the crate version (R04-F16) instead of a
    // copy that silently drifts from `Cargo.toml`.
    let placeholder = r#"name="DiscordGameForger" version="0.1.0.0""#;
    assert!(
        manifest.contains(placeholder),
        "app.manifest no longer contains the assemblyIdentity placeholder"
    );
    let identity = format!(r#"name="DiscordGameForger" version="{version}""#);
    let manifest = manifest.replace(placeholder, &identity);

    // Explorer's Details tab shows the same four-part version as the app (`0.1.0.1`).
    let packed = version
        .split('.')
        .map(|part| part.parse::<u64>().expect("numeric version part"))
        .fold(0u64, |acc, part| (acc << 16) | (part & 0xffff));
    let mut res = winresource::WindowsResource::new();
    res.set_icon("assets/app.ico")
        .set("ProductName", "Discord Game Forger")
        .set("FileDescription", "Discord Game Forger")
        .set("OriginalFilename", "DiscordGameForger.exe")
        .set("FileVersion", &version)
        .set("ProductVersion", &version)
        .set_version_info(winresource::VersionInfo::FILEVERSION, packed)
        .set_version_info(winresource::VersionInfo::PRODUCTVERSION, packed)
        .set_manifest(&manifest);
    res.compile().expect("embedding Windows resources failed");
}

/// The crate version as a four-part Windows version (`0.1.0` -> `0.1.0.0`); a
/// snapshot build (`0.1.0+3`) supplies the fourth part (`0.1.0.3`).
fn manifest_version() -> String {
    let version = env::var("CARGO_PKG_VERSION").expect("CARGO_PKG_VERSION");
    let base = version.split(['-', '+']).next().unwrap_or(version.as_str());
    let snapshot = version
        .split_once('+')
        .map(|(_, build)| build)
        .filter(|build| !build.is_empty() && build.bytes().all(|b| b.is_ascii_digit()))
        .unwrap_or("0");
    let mut parts: Vec<String> = base.split('.').map(str::to_owned).collect();
    parts.resize(3, "0".to_owned());
    parts.push(snapshot.to_owned());
    parts.truncate(4);
    parts.join(".")
}
