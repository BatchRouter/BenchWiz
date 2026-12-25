fn main() {
    println!("cargo:rerun-if-changed=assets/benchwiz.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        for name in ["benchwiz", "bwiz", "benchwiz-desktop"] {
            winresource::WindowsResource::new()
                .set_icon("assets/benchwiz.ico")
                .set("CompanyName", "BatchRouter")
                .set("ProductName", "BenchWiz")
                .set(
                    "FileDescription",
                    "Command and temporary-file I/O benchmarking",
                )
                .set("OriginalFilename", &format!("{name}.exe"))
                .compile_for(name)
                .expect("compile the BenchWiz Windows icon resource");
        }
    }
}
