// Windows: embed the app icon (assets/icon/PadTester.res, compiled from PadTester.rc with `zig rc` or `windres`)
// so Explorer, the taskbar and the Desktop shortcut show the HTT mark.
fn main() {
    println!("cargo:rerun-if-changed=assets/icon/PadTester.res");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/icon/PadTester.res");
        println!("cargo:rustc-link-arg-bins={}", p.display());
    }
}
