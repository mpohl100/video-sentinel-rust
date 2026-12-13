fn main() {
    if std::env::var_os("CARGO_CFG_TARGET_OS").is_some_and(|target_os| target_os == "windows") {
        for library in [
            "Ole32", "OleAut32", "OlePro32", "Shlwapi", "Strmiids", "Ksproxy", "Uuid", "Vfw32",
            "Secur32", "Mfplat", "Mf", "Mfuuid",
        ] {
            println!("cargo:rustc-link-lib={library}");
        }
    }
}
