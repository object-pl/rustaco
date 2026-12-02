//! Compiles the grammars that are vendored as C sources in `grammars/` (WGSL, PHL).
//! The other grammars come from crates and build themselves.

fn main() {
    for (feature, dir, name) in [("WGSL", "grammars/wgsl", "wgsl"), ("PHL", "grammars/phl", "phl")] {
        println!("cargo:rerun-if-changed={dir}");
        if std::env::var_os(format!("CARGO_FEATURE_{feature}")).is_none() {
            continue;
        }
        let mut build = cc::Build::new();
        build.include(dir).file(format!("{dir}/parser.c"));
        let scanner = format!("{dir}/scanner.c");
        if std::path::Path::new(&scanner).exists() {
            build.file(scanner);
        }
        build
            .flag_if_supported("-Wno-unused-parameter")
            .flag_if_supported("-Wno-unused-but-set-variable")
            .flag_if_supported("-Wno-trigraphs")
            .flag_if_supported("-Wno-implicit-fallthrough")
            .compile(&format!("tree-sitter-{name}"));
    }
}
