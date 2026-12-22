#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]

mod desktop;

fn main() {
    let project = std::env::args_os().nth(1).map(std::path::PathBuf::from);
    if let Err(error) = desktop::run(project) {
        eprintln!("{error:#}");
        std::process::exit(1);
    }
}
