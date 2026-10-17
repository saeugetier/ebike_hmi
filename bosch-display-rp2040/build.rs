fn main() {
    // Re-run this build script if memory.x changes
    println!("cargo:rerun-if-changed=memory.x");
    // Make the linker find memory.x in the project root
    println!("cargo:rustc-link-search={}", std::env::current_dir().unwrap().display());
}
