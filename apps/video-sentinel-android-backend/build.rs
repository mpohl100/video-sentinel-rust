use camino::Utf8PathBuf;
use uniffi::{GenerateOptions, TargetLanguage};

fn main() {
    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").expect("Cargo sets CARGO_MANIFEST_DIR");
    let udl = Utf8PathBuf::from(&manifest_dir).join("src/video_sentinel_android_backend.udl");
    uniffi::generate_scaffolding(&udl).expect("generate UniFFI Rust scaffolding");

    let out_dir =
        Utf8PathBuf::from(std::env::var("OUT_DIR").expect("Cargo sets OUT_DIR")).join("kotlin");
    let options = GenerateOptions {
        languages: vec![TargetLanguage::Kotlin],
        source: udl,
        out_dir,
        format: false,
        ..GenerateOptions::default()
    };
    uniffi::generate(options).expect("generate Kotlin FFI bindings");

    println!("cargo:rerun-if-changed=src/video_sentinel_android_backend.udl");
    println!("cargo:rerun-if-changed=uniffi.toml");
}
