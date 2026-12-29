//! Gives the program its icon, its manifest and what Explorer says about it.
fn main() {
    println!("cargo:rerun-if-changed=res");
    let mut r = winresource::WindowsResource::new();
    r.set_icon("res/azmuth.ico")
        .set_manifest_file("res/smooth.manifest")
        .set("ProductName", "Azmuth Dock")
        .set("FileDescription", "Azmuth Dock")
        .set("CompanyName", "Azmuth")
        .set("OriginalFilename", "azmuth-dock.exe")
        .set("LegalCopyright", "Azmuth modifications; Smooth Pro by 100dayvibecoding, based on Smooth by fursonek; GPL-3.0");
    if let Err(e) = r.compile() {
        // The program works without it, for those who build without the resource compiler.
        println!("cargo:warning=no icon: {e}");
    }
}
