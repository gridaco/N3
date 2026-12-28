//! Compiles the C++ part and links it to the OpenUSD that `openusd.py` builds.

use std::path::Path;

/// Where `openusd.py` puts it. A plug-in for another program needs the one that the program has,
/// and names its folder in `N3_OPENUSD`.
const OPENUSD: &str = "../../.cache/engine/openusd/26.11.1";

fn main() {
    println!("cargo::rerun-if-changed=src/bridge.rs");
    for header in [
        "around.h",
        "ask.h",
        "bones.h",
        "completed.h",
        "files.h",
        "hydra.h",
        "loops.h",
        "mended.h",
        "smooth.h",
        "stage.h",
        "watch.h",
    ] {
        println!("cargo::rerun-if-changed=src/{header}");
    }
    let sources = [
        "around",
        "bones",
        "completed",
        "files",
        "hydra",
        "inspect",
        "loops",
        "mended",
        "networks",
        "smooth",
        "stage",
        "watch",
    ]
    .map(|name| format!("src/{name}.cpp"));
    for source in &sources {
        println!("cargo::rerun-if-changed={source}");
    }

    println!("cargo::rerun-if-env-changed=N3_OPENUSD");
    let openusd = std::env::var("N3_OPENUSD").unwrap_or_else(|_| OPENUSD.to_owned());
    // Asked for now, because this program stays the same when somebody moves the whole folder.
    let here = std::env::var("CARGO_MANIFEST_DIR").expect("cargo sets it");
    let openusd = Path::new(&here).join(openusd);
    // Whoever has more C++ needs the same.
    println!("cargo::metadata=openusd={}", openusd.display());
    let library = openusd.join("lib/libusd_ms.dylib");
    println!("cargo::rerun-if-changed={}", library.display());
    if !library.exists() {
        println!(
            "cargo::error=OpenUSD is not here yet. Run `python3 engine/hydra/openusd.py`, which builds it."
        );
        return;
    }

    cxx_build::bridge("src/bridge.rs")
        .files(sources)
        .std("c++17")
        // As system headers, so that their warnings are not ours.
        .flag("-isystem")
        .flag(openusd.join("include").to_str().expect("a path in UTF-8"))
        .compile("n3-hydra");

    // OpenSubdiv becomes a part of our programs. The shared one is next to OpenUSD, where only
    // OpenUSD finds it. The linker prefers it to a static one in the same folder, so that one
    // is copied to a folder that comes first.
    let ours = std::env::var("OUT_DIR").expect("cargo sets it");
    let opensubdiv = Path::new(&ours).join("libosdCPU.a");
    std::fs::copy(openusd.join("lib/libosdCPU.a"), opensubdiv).expect("a copy of OpenSubdiv");
    println!("cargo::rustc-link-search=native={ours}");
    println!("cargo::rustc-link-lib=static=osdCPU");

    println!("cargo::rustc-link-search=native={}/lib", openusd.display());
    println!("cargo::rustc-link-lib=dylib=usd_ms");
}
