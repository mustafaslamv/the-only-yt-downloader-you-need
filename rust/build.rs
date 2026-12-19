fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        res.set("ProductName", "YouTube Downloader");
        res.set("FileDescription", "YouTube Downloader");
        res.set("LegalCopyright", "YouTube Downloader");
        let _ = res.compile();
    }
}
