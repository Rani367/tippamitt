//! Compiles the Swift speech bridge into a static library. Needs only Xcode.

use std::{env, error::Error, path::PathBuf, process::Command};

/// Oldest macOS the bridge runs on, unless `MACOSX_DEPLOYMENT_TARGET` says otherwise.
const DEFAULT_MACOS: &str = "14.0";

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo:rerun-if-changed=swift");
    println!("cargo:rerun-if-env-changed=MACOSX_DEPLOYMENT_TARGET");

    if env::var("CARGO_CFG_TARGET_OS")? != "macos" {
        return Err("the voice crate only supports macOS".into());
    }
    let arch = match env::var("CARGO_CFG_TARGET_ARCH")?.as_str() {
        "aarch64" => "arm64",
        "x86_64" => "x86_64",
        other => return Err(format!("unsupported architecture: {other}").into()),
    };
    let macos = env::var("MACOSX_DEPLOYMENT_TARGET").unwrap_or_else(|_| DEFAULT_MACOS.into());
    let out = PathBuf::from(env::var("OUT_DIR")?);

    let mut sources = Vec::new();
    for entry in std::fs::read_dir("swift")? {
        let path = entry?.path();
        if path.extension().is_some_and(|e| e == "swift") {
            sources.push(path);
        }
    }
    sources.sort();

    let status = Command::new("xcrun")
        .args([
            "--sdk",
            "macosx",
            "swiftc",
            "-parse-as-library",
            "-emit-library",
            "-static",
        ])
        .args([
            "-module-name",
            "VoiceBridge",
            "-swift-version",
            "6",
            "-O",
            "-warnings-as-errors",
        ])
        .args(["-target", &format!("{arch}-apple-macosx{macos}")])
        .arg("-o")
        .arg(out.join("libvoice_bridge.a"))
        .args(&sources)
        .status()?;
    if !status.success() {
        return Err(
            "swiftc could not build the speech bridge; it needs the macOS 26 SDK or later".into(),
        );
    }

    let sdk = xcrun(&["--sdk", "macosx", "--show-sdk-path"])?;
    let swiftc = PathBuf::from(xcrun(&["--find", "swiftc"])?);
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-search=native={sdk}/usr/lib/swift");
    if let Some(usr) = swiftc.parent().and_then(|bin| bin.parent()) {
        println!(
            "cargo:rustc-link-search=native={}",
            usr.join("lib/swift/macosx").display()
        );
    }
    println!("cargo:rustc-link-lib=static=voice_bridge");
    // Rust targets macOS 11 by default, where Swift's concurrency library was not part of the
    // system, so the linker looks for it through the run path. Cargo applies this to our own tests
    // only: a program using this crate needs the same argument, or MACOSX_DEPLOYMENT_TARGET=14.0.
    println!("cargo:rustc-link-arg=-Wl,-rpath,/usr/lib/swift");
    Ok(())
}

fn xcrun(args: &[&str]) -> Result<String, Box<dyn Error>> {
    let output = Command::new("xcrun").args(args).output()?;
    if !output.status.success() {
        return Err(format!("xcrun {args:?} failed").into());
    }
    Ok(String::from_utf8(output.stdout)?.trim().to_owned())
}
