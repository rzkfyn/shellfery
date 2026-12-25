fn main() {
    #[cfg(target_os = "windows")]
    {
        let strawberry_paths = [
            r"C:\Strawberry\c\bin",
            r"C:\Strawberry\perl\site\bin",
            r"C:\Strawberry\perl\bin",
        ];
        if let Ok(current_path) = std::env::var("PATH") {
            let mut new_path = current_path;
            for p in &strawberry_paths {
                if std::path::Path::new(p).exists() && !new_path.contains(p) {
                    new_path = format!("{};{}", p, new_path);
                }
            }
            std::env::set_var("PATH", new_path);
        }
    }

    // Integration tests that link Tauri need the Common Controls v6 manifest on Windows,
    // otherwise the test exe dies with STATUS_ENTRYPOINT_NOT_FOUND. The app gets it from tauri_build.
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg-tests=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg-tests=/MANIFESTDEPENDENCY:type='win32' name='Microsoft.Windows.Common-Controls' version='6.0.0.0' processorArchitecture='*' publicKeyToken='6595b64144ccf1df' language='*'");
    }

    tauri_build::build()
}
