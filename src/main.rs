#![windows_subsystem = "windows"]
#[cfg(any(windows, target_os = "linux"))]
mod desktop;
#[cfg(any(windows, target_os = "linux"))]
fn main() -> gtk::glib::ExitCode {
    // Use Fontconfig's CJK fallback on both desktops. Respect explicit
    // overrides and set this before GTK initializes Pango or spawns threads.
    #[cfg(windows)]
    if std::env::var_os("PANGOCAIRO_BACKEND").is_none() {
        // MSYS2's Pango reads UCRT getenv, which caches its own copy of
        // the environment. SetEnvironmentVariableW alone cannot update it.
        #[link(name = "ucrtbase", kind = "raw-dylib")]
        unsafe extern "C" {
            fn _putenv_s(name: *const std::ffi::c_char, value: *const std::ffi::c_char) -> i32;
        }
        // SAFETY: Both arguments are static C strings. GTK has not started.
        unsafe { _putenv_s(c"PANGOCAIRO_BACKEND".as_ptr(), c"fc".as_ptr()) };
    }
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--check-package")) {
        return desktop::check_package();
    }
    desktop::run()
}
#[cfg(not(any(windows, target_os = "linux")))]
fn main() {
    eprintln!("当前版本支持 Linux 和 Windows。")
}
