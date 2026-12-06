fn main() {
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../assets/icon.ico");
        res.set("ProductName", "GTA VI Launcher — NVIDIA Larp Edition");
        res.set("FileDescription", "GTA VI Launcher (NVIDIA Larp Edition) by @refrakus");
        res.set("CompanyName", "@refrakus");
        res.set("LegalCopyright", "Fan-made configuration launcher — no game files included");
        res.set("OriginalFilename", "GTA6Launcher.exe");
        let _ = res.compile();
    }
}
