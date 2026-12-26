fn main() {
    slint_build::compile("ui/app.slint").expect("slint");
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_WINDOWS").is_ok() {
        let mut res = winresource::WindowsResource::new();
        res.set_icon_with_id("icons/icon.ico", "1");
        res.compile().expect("resources");
    }
}
