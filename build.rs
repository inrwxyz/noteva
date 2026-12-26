fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    if cfg!(target_os = "windows") && std::path::Path::new("assets/icon.ico").is_file() {
        let mut res = winres::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        res.set("ProductName", "Noteva");
        res.set("FileDescription", "Noteva — Offline Writing & Journal App");
        res.set("CompanyName", "inrwxyz");
        let _ = res.compile();
    }
}
