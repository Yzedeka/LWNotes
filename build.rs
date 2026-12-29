fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-changed=assets/tray.ico");
    println!("cargo:rerun-if-changed=assets/app.manifest");

    let mut res = tauri_winres::WindowsResource::new();
    res.set_icon_with_id("assets/icon.ico", "1");
    res.set_icon_with_id("assets/tray.ico", "2");
    res.set_manifest_file("assets/app.manifest");
    res.set("ProductName", "LW Notes");
    res.set("FileDescription", "LW Notes — native sticky notes");
    res.set("CompanyName", "Zeax, ORG");
    res.set("LegalCopyright", "Copyright (c) Zeax, ORG");
    res.set("OriginalFilename", "lw-notes.exe");
    res.set("FileVersion", "0.2.0.0");
    res.set("ProductVersion", "0.2.0.0");
    res.set("InternalName", "lw-notes");
    res.compile().expect("failed to compile Windows resources");
}
