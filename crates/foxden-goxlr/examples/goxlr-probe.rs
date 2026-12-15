//! Prints what the GoXLR driver and each connected mixer report. An argument names the driver's
//! API library to load in place of the installed one.

fn main() {
    #[cfg(windows)]
    {
        let library = std::env::args_os().nth(1).map(std::path::PathBuf::from);
        println!("foxden goxlr probe {}", env!("CARGO_PKG_VERSION"));
        for line in foxden_goxlr::report(library.as_deref()) {
            println!("{line}");
        }
    }
}
