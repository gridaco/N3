//! Compiles the part that Hydra talks to.

fn main() {
    println!("cargo::rerun-if-changed=src/bridge.rs");
    let sources = ["buffer", "delegate", "pass", "plugin"].map(|name| format!("src/{name}.cpp"));
    for header in ["buffer.h", "delegate.h", "pass.h"].map(|name| format!("src/{name}")) {
        println!("cargo::rerun-if-changed={header}");
    }
    for source in &sources {
        println!("cargo::rerun-if-changed={source}");
    }

    let openusd = std::env::var("DEP_N3_HYDRA_OPENUSD").expect("n3-hydra says where it is");
    let mut build = cxx_build::bridge("src/bridge.rs");
    build
        .files(sources)
        .std("c++17")
        // As system headers, so that their warnings are not ours.
        .flag("-isystem")
        .flag(format!("{openusd}/include"))
        // Nobody calls the part that makes the plug-in known. OpenUSD finds it by itself.
        .link_lib_modifier("+whole-archive");
    // OpenUSD's own build says this about each of its parts.
    for part in [
        "MFB_PACKAGE_NAME",
        "MFB_ALT_PACKAGE_NAME",
        "MFB_PACKAGE_MODULE",
    ] {
        build.define(part, "n3_usdview");
    }
    build.compile("n3-usdview");

    println!("cargo::rustc-link-arg-cdylib=-Wl,-rpath,{openusd}/lib");
    // An OpenUSD that knows Python calls these in its headers. The host brings them along.
    for function in [
        "_PyBool_FromLong",
        "_PyFloat_FromDouble",
        "_PyLong_FromLong",
        "__Py_Dealloc",
    ] {
        println!("cargo::rustc-link-arg-cdylib=-Wl,-U,{function}");
    }
}
