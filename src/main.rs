#![windows_subsystem = "windows"]
#[cfg(windows)]
include!("win.rs");
#[cfg(not(windows))]
fn main() {
    eprintln!("请在 Windows 上运行。")
}
