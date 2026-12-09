fn main() {
    // Expose the target triple parts so `current_platform()` names the
    // platform the binary was built for (matters when cross-compiling).
    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap();
    let arch = std::env::var("CARGO_CFG_TARGET_ARCH").unwrap();
    println!("cargo:rustc-env=IDRAFT_TARGET_OS={os}");
    println!("cargo:rustc-env=IDRAFT_TARGET_ARCH={arch}");
    println!("cargo:rerun-if-env-changed=IDRAFT_OFFICIAL_BUILD");
}
