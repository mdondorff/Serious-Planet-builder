//! `intel_tex_2`'s prebuilt ISPC kernels (ADR 0140, `cargo xtask pack-assets`) reference the C++ runtime (`__gxx_personality_v0`) on Linux,
//! where rustc does not link it by itself: link libstdc++ there. Windows links the MSVC runtime already.
fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux") {
        println!("cargo:rustc-link-lib=dylib=stdc++");
    }
}
