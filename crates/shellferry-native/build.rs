fn main() {
    // GPUI loads the window and taskbar icon from resource 1 of the executable.
    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=icon.rc");
        println!("cargo:rerun-if-changed=../../src-tauri/icons/icon.ico");
        embed_resource::compile("icon.rc", embed_resource::NONE)
            .manifest_optional()
            .expect("failed to embed the icon");
    }
}
