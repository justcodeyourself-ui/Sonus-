fn main() {
    println!("cargo:rerun-if-changed=assets/icon.png");
    let path = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("Sonus.ico");
    let icon = image::open("assets/icon.png").unwrap().resize_exact(
        256,
        256,
        image::imageops::FilterType::Lanczos3,
    );
    icon.save(path.with_extension("png")).unwrap();
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref()!=Ok("windows"){return;}
    icon.save(&path).unwrap();
    winresource::WindowsResource::new()
        .set_icon(path.to_str().unwrap())
        .set("ProductName", "Sonus Native")
        .set("FileDescription", "Sonus")
        .compile()
        .unwrap();
}
