//! Builds the official Luau parser in `luau/`. Only the parser is there: no compiler and no virtual machine,
//! so this program has nothing that could run a script.
fn main() {
    let mut build = cc::Build::new();
    build
        .cpp(true)
        .std("c++17")
        .warnings(false)
        .opt_level(2)
        .include("luau/Ast/include")
        .include("luau/Common/include")
        .file("luau/read.cpp");
    for folder in ["luau/Ast/src", "luau/Common/src"] {
        let mut files: Vec<_> = std::fs::read_dir(folder)
            .expect("the Luau sources are part of this package")
            .filter_map(|f| f.ok().map(|f| f.path()))
            .filter(|p| p.extension().is_some_and(|e| e == "cpp"))
            .collect();
        files.sort();
        build.files(files);
    }
    if std::env::var("CARGO_CFG_TARGET_ENV").is_ok_and(|e| e == "msvc") {
        build.flag("/EHsc");
    }
    build.compile("luau_read");
    println!("cargo:rerun-if-changed=luau");
}
