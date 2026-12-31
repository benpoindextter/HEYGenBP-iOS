// Only for this Windows computer's GNU toolchain, which lacks the shlwapi
// import library egui needs for opening links. Nothing happens on a Mac.
fn main() {
    let target = std::env::var("TARGET").unwrap_or_default();
    if target.ends_with("windows-gnu") {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("winlibs");
        println!("cargo:rustc-link-search=native={}", dir.display());
    }
    println!("cargo:rerun-if-changed=build.rs");
}
