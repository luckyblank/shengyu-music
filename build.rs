fn main() {
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rerun-if-changed=build/icon.ico");
        println!("cargo:rerun-if-changed=Cargo.toml");
        winresource::WindowsResource::new()
            .set_language(0x0804)
            .set_icon("build/icon.ico")
            .set("ProductName", "声屿音乐")
            .set("FileDescription", "声屿音乐 · 夜航")
            .set("CompanyName", "声屿音乐")
            .set("OriginalFilename", "shengyu.exe")
            .compile()
            .expect("Windows icon and version resources");
    }
}
