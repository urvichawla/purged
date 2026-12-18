fn main() {
    println!("cargo:rerun-if-changed=../../packaging/windows/purged.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut res = winresource::WindowsResource::new();
    res.set_icon("../../packaging/windows/purged.ico")
        .set("ProductName", "Purged")
        .set("FileDescription", "Purged")
        .set("InternalName", "purged.exe")
        .set("OriginalFilename", "purged.exe");
    if let Err(err) = res.compile() {
        panic!("could not add the Windows icon: {err}");
    }
}
