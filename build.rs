//! Puts the icon and the app's details into the Windows program file.

fn main() -> std::io::Result<()> {
    println!("cargo:rerun-if-changed=assets/undertone.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return Ok(());
    }
    winresource::WindowsResource::new()
        .set_icon("assets/undertone.ico")
        .set("ProductName", "Undertone")
        .set("FileDescription", "Undertone")
        .compile()
}
