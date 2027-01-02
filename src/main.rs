#![windows_subsystem = "windows"]
#[cfg(windows)]
include!("win.rs");
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
fn main() -> gtk::glib::ExitCode {
    linux::run()
}
#[cfg(not(any(windows, target_os = "linux")))]
fn main() {
    eprintln!("当前版本支持 Linux 和 Windows。")
}
