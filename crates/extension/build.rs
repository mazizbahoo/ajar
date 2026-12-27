//! Takes the built host in. Without one everything compiles all the same, and only running an extension fails.
fn main() {
    let built = std::path::Path::new("host/dist/host.cjs");
    println!("cargo:rerun-if-changed={}", built.display());
    let to = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("host.cjs");
    if !built.is_file() {
        println!("cargo:warning=The extension host isn't built. Run `npm run build:host` first.");
        std::fs::write(to, "").unwrap();
    } else {
        std::fs::copy(built, to).unwrap();
    }
}
