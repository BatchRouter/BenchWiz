fn main() {
    println!("cargo:rerun-if-changed=assets/benchwiz.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        winresource::WindowsResource::new()
            .set_icon("assets/benchwiz.ico")
            .set("CompanyName", "BatchRouter")
            .set("ProductName", "BenchWiz")
            .set(
                "FileDescription",
                "Command and temporary-file I/O benchmarking",
            )
            .set("OriginalFilename", "benchwiz.exe")
            .compile_for("benchwiz")
            .expect("compile the BenchWiz Windows icon resource");
    }
}
