//! Compiles the C++ part and links it to the OpenUSD that `openusd.py` builds.

use std::path::Path;

const OPENUSD: &str = "../../.cache/engine/openusd/26.11.1";

fn main() {
    println!("cargo::rerun-if-changed=src/bridge.rs");
    for header in ["ask.h", "hydra.h", "stage.h", "watch.h"] {
        println!("cargo::rerun-if-changed=src/{header}");
    }
    let sources = ["src/hydra.cpp", "src/stage.cpp", "src/watch.cpp"];
    for source in sources {
        println!("cargo::rerun-if-changed={source}");
    }

    let openusd = Path::new(env!("CARGO_MANIFEST_DIR")).join(OPENUSD);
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

    println!("cargo::rustc-link-search=native={}/lib", openusd.display());
    println!("cargo::rustc-link-lib=dylib=usd_ms");
}
