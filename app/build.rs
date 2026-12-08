// Gives the Windows program its icon and file details. Nothing to do on other systems.
fn main() {
    println!("cargo:rerun-if-changed=../packaging/icons/rustle.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../packaging/icons/rustle.ico");
        res.set("ProductName", "Rustle");
        res.set("FileDescription", "Rustle — Make music with loops, beats and instruments.");
        res.set("CompanyName", "webhookstudios");
        res.set("LegalCopyright", "Copyright 2026 Kaleb Schuster (webhookstudios). MIT License.");
        if let Err(e) = res.compile() {
            println!("cargo:warning=No Windows icon: {e}");
        }
    }
}
