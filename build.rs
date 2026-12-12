fn main() {
    // Embed an application manifest on Windows/MSVC. Declaring Windows 8+
    // support is what allows layered *child* windows, which the 24H2+ desktop
    // layer needs.
    let target = std::env::var("TARGET").unwrap_or_default();
    if target.contains("windows") && target.contains("msvc") {
        let m = std::path::Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap())
            .join("idleframe.manifest");
        println!("cargo:rerun-if-changed=idleframe.manifest");
        println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg-bins=/MANIFESTINPUT:{}", m.display());
    }
}
