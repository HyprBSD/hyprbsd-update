//! The base run.rs finds Noto's fonts and the hyprbsd package's files under: HYPRBSD_UPDATE_LOCALBASE,
//! /usr/local without it, as UPDATE_LOCALBASE.

fn main() {
    println!("cargo::rerun-if-env-changed=HYPRBSD_UPDATE_LOCALBASE");
    let localbase = std::env::var("HYPRBSD_UPDATE_LOCALBASE").unwrap_or_else(|_| "/usr/local".to_owned());
    println!("cargo::rustc-env=UPDATE_LOCALBASE={localbase}");
}
