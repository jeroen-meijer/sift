fn main() {
    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=../assets/brand/icon.ico");
        winresource::WindowsResource::new()
            .set_icon("../assets/brand/icon.ico")
            .set("ProductName", "Sift")
            .set("FileDescription", "Sift")
            .compile()
            .expect("compile the Windows app icon");
    }
}
