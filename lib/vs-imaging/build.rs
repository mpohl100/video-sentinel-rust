fn main() {
    if std::env::var_os("CARGO_CFG_TARGET_OS").is_some_and(|target_os| target_os == "windows") {
        println!("cargo:rustc-link-lib=Ole32");
    }
}
