use super::*;
use std::{
    fs,
    io::{self, Read, Seek},
    path::Path,
    process::{Command, Stdio},
};

const FILES: [(&str, u64); 2] = [("silero_vad.onnx", 4 << 20), ("zh.tzf", 64 << 20)];

pub(super) fn user_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    return std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .map(|p| p.join("Tachygrophos/models"));
    #[cfg(unix)]
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".local/share")))
        .map(|p| p.join("tachygrophos/models"))
}
fn complete(dir: &Path) -> bool {
    FILES.iter().all(|(name, _)| dir.join(name).is_file())
}
pub(super) fn locate() -> Option<PathBuf> {
    let portable = std::env::current_exe()
        .ok()
        .map(|p| p.with_file_name("models"));
    [
        std::env::var_os("MODEL_DIR").map(PathBuf::from),
        portable,
        #[cfg(windows)]
        std::env::var_os("TACHYGROPHOS_BUNDLED_MODELS").map(PathBuf::from),
        user_dir(),
    ]
    .into_iter()
    .flatten()
    .find(|p| complete(p))
}

fn download(name: &str, limit: u64, to: &Path) -> Result<(), String> {
    // Disable curlrc and restrict redirects to HTTPS. No audio or transcript is sent.
    let mut gz = tempfile::tempfile().map_err(|e| e.to_string())?;
    #[cfg(unix)]
    let mut command = Command::new("curl");
    #[cfg(windows)]
    let mut command = {
        use std::os::windows::process::CommandExt;
        let system =
            PathBuf::from(std::env::var_os("SystemRoot").ok_or("无法定位 Windows 系统目录")?);
        let mut c = Command::new(system.join("System32/curl.exe"));
        c.creation_flags(0x08000000);
        c
    };
    let status = command
        .args([
            "-q",
            "-fsSL",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--max-filesize",
            "50331648",
            "--connect-timeout",
            "15",
            "--max-time",
            "300",
        ])
        .arg(format!(
            "https://huggingface.co/TelegramMessenger/TinyASR/resolve/main/models/{name}.gz"
        ))
        .stdin(Stdio::null())
        .stdout(Stdio::from(gz.try_clone().map_err(|e| e.to_string())?))
        .status()
        .map_err(|e| format!("无法启动 curl，请安装 curl 或手动放置模型 ({e})"))?;
    if !status.success() {
        return Err(format!(
            "下载 {name} 失败，请检查网络或手动放置模型 ({status})"
        ));
    }
    gz.rewind().map_err(|e| e.to_string())?;
    let mut out = fs::File::create(to).map_err(|e| e.to_string())?;
    let mut decoded = flate2::read::GzDecoder::new(gz).take(limit + 1);
    let n = io::copy(&mut decoded, &mut out).map_err(|e| format!("解压 {name} 失败 ({e})"))?;
    if n > limit {
        return Err(format!("{name} 文件过大"));
    }
    Ok(())
}

fn install(
    dir: &Path,
    fetch: impl Fn(&str, u64, &Path) -> Result<(), String>,
) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let staging = tempfile::tempdir_in(dir).map_err(|e| e.to_string())?;
    for (name, limit) in FILES {
        fetch(name, limit, &staging.path().join(name))?
    }
    tinyasr_gui::verify_models(staging.path())?;
    for (name, _) in FILES {
        fs::rename(staging.path().join(name), dir.join(name)).map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub(super) fn install_default() -> Result<(), String> {
    let dir = user_dir().ok_or("找不到用户数据目录")?;
    install(&dir, download)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fresh_or_incomplete_install_needs_setup() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(!complete(tmp.path()));
        fs::write(tmp.path().join("zh.tzf"), b"placeholder").unwrap();
        assert!(!complete(tmp.path()));
        fs::write(tmp.path().join("silero_vad.onnx"), b"placeholder").unwrap();
        assert!(complete(tmp.path()));
    }

    #[test]
    fn partial_install_never_replaces_existing_files() {
        let tmp = tempfile::tempdir().unwrap();
        let old = tmp.path().join("silero_vad.onnx");
        fs::write(&old, b"old").unwrap();
        assert!(!complete(tmp.path()));
        assert!(
            install(tmp.path(), |_, _, to| fs::write(to, b"bad")
                .map_err(|e| e.to_string()))
            .unwrap_err()
            .contains("SHA-256")
        );
        assert_eq!(fs::read(&old).unwrap(), b"old");
        assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 1);
    }
}
