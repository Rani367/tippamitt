//! The speech bridge in `voice` needs Swift's concurrency library, which every program finds through its own run path.
//! See the build script of that crate.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rustc-link-arg-tests=-Wl,-rpath,/usr/lib/swift");
}
