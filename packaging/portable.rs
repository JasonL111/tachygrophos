// The Windows distribution is a GUI launcher with an appended ZIP. Do not
// load GTK in this process: its DLLs live beside the extracted application.
#![windows_subsystem = "windows"]
#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
fn main() {
    if let Err(err) = launcher::run() {
        if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--check-package")) {
            eprintln!("{err}");
            std::process::exit(1);
        }
        #[link(name = "user32")]
        unsafe extern "system" {
            fn MessageBoxW(hwnd: usize, text: *const u16, title: *const u16, flags: u32) -> i32;
        }
        let msg = format!("无法启动 Tachygrophos，请检查磁盘空间或重新下载。\n{err}\0");
        let text: Vec<_> = msg.encode_utf16().collect();
        let title: Vec<_> = "Tachygrophos\0".encode_utf16().collect();
        // SAFETY: both UTF-16 strings stay alive through this synchronous call.
        unsafe {
            MessageBoxW(0, text.as_ptr(), title.as_ptr(), 0x10);
        }
        std::process::exit(1);
    }
}

#[cfg(windows)]
mod launcher {
    use sha2::{Digest, Sha256};
    use std::{
        env,
        fs::{self, File},
        io::{self, Read},
        path::{Path, PathBuf},
        process::Command,
    };
    use zip::ZipArchive;
    type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

    fn digest(path: &Path) -> io::Result<String> {
        let mut h = Sha256::new();
        io::copy(&mut File::open(path)?, &mut h)?;
        Ok(format!("{:x}", h.finalize()))
    }

    // Only publish complete trees. Concurrent first launches may race to
    // rename their private staging directories, but never share partial files.
    fn install(zip: &mut ZipArchive<File>, root: &Path, group: &str) -> Result<PathBuf> {
        let mut manifest = String::new();
        zip.by_name(&format!("{group}.sha256"))?
            .read_to_string(&mut manifest)?;
        let id = format!("{:x}", Sha256::digest(manifest.as_bytes()));
        let dest = root.join(format!("{group}-{}", &id[..24]));
        let check = |dir: &Path| -> Result<()> {
            for line in manifest.lines() {
                let (sha, name) = line.split_once("  ").ok_or("Invalid manifest")?;
                let file = dir.join(name);
                if !file.is_file()
                    || (matches!(
                        file.extension().and_then(|v| v.to_str()),
                        Some("exe" | "dll" | "tzf" | "onnx")
                    ) && digest(&file)? != sha)
                {
                    return Err(format!("缓存不完整，请删除后重试 {}", dest.display()).into());
                }
            }
            Ok(())
        };
        if !dest.exists() {
            let tmp = tempfile::tempdir_in(root)?;
            for line in manifest.lines() {
                let (sha, name) = line.split_once("  ").ok_or("Invalid manifest")?;
                let mut input = zip.by_name(&format!("{group}/{name}"))?;
                let safe = input.enclosed_name().ok_or("Invalid path")?;
                let rel = safe.strip_prefix(group)?;
                if !input.is_file()
                    || rel
                        .components()
                        .any(|c| !matches!(c, std::path::Component::Normal(_)))
                {
                    return Err("Invalid entry".into());
                }
                let out = tmp.path().join(rel);
                fs::create_dir_all(out.parent().ok_or("Invalid path")?)?;
                io::copy(&mut input, &mut File::create_new(&out)?)?;
                if digest(&out)? != sha {
                    return Err("Invalid package checksum".into());
                }
            }
            match fs::rename(tmp.path(), &dest) {
                Ok(()) => return Ok(dest),
                Err(e) if !dest.is_dir() => return Err(e.into()),
                _ => {}
            }
        }
        check(&dest)?;
        Ok(dest)
    }

    pub fn run() -> Result<()> {
        let root = PathBuf::from(env::var_os("LOCALAPPDATA").ok_or("Missing LOCALAPPDATA")?)
            .join("Tachygrophos/portable");
        if !root.is_absolute() {
            return Err("Invalid LOCALAPPDATA".into());
        }
        fs::create_dir_all(&root)?;
        let mut archive = ZipArchive::new(File::open(env::current_exe()?)?)?;
        let models = install(&mut archive, &root, "models")?;
        let app = install(&mut archive, &root, "runtime")?;
        let mut child = Command::new(app.join("bin/Tachygrophos.exe"));
        child
            .args(env::args_os().skip(1))
            .env("TACHYGROPHOS_BUNDLED_MODELS", models);
        let status = child.status()?;
        std::process::exit(status.code().unwrap_or(1))
    }
}
