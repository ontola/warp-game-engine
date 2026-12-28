fn main() {
    println!("cargo:rerun-if-changed=core");
    println!("cargo:rerun-if-changed=src/core.cpp");
    let mut build = cc::Build::new();
    // Every build gives the same samples: no fused multiply-adds, no fast
    // maths. Always optimised, or a debug build cannot keep up with playback.
    build.cpp(true).warnings(false).std("c++17").file("src/core.cpp").opt_level(3).cpp_link_stdlib(None);
    for flag in ["-ffp-contract=off", "-fno-math-errno", "-fno-exceptions", "-fno-rtti"] {
        build.flag_if_supported(flag);
    }
    if std::env::var("TARGET").unwrap().starts_with("wasm32") {
        // Needs no C++ library. Every browser with WebGPU has SIMD.
        build.flag("-ffreestanding").flag("-msimd128");
        if std::env::var("HOST").unwrap().contains("windows") {
            build.archiver("llvm-ar");
        }
    }
    build.compile("glasspack_core");
}
