use super::*;
use std::{
    fs,
    io::{self, Read, Seek},
    path::Path,
    process::{Command, Stdio},
};

const FILES: [(&str, u64); 2] = [("silero_vad.onnx", 4 << 20), ("zh.tzf", 64 << 20)];

fn user_dir() -> Option<PathBuf> {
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
        user_dir(),
    ]
    .into_iter()
    .flatten()
    .find(|p| complete(p))
}

fn download(name: &str, limit: u64, to: &Path) -> Result<(), String> {
    // Disable curlrc and restrict redirects to HTTPS. No audio or transcript is sent.
    let mut gz = tempfile::tempfile().map_err(|e| e.to_string())?;
    let status = Command::new("curl")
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

#[derive(Default)]
pub(super) struct Setup {
    pub file: Option<PathBuf>,
    rx: Option<Receiver<Result<(), String>>>,
    error: String,
}
impl Setup {
    pub fn new(file: Option<PathBuf>) -> Self {
        Self {
            file,
            ..Default::default()
        }
    }
    fn begin(&mut self, ctx: Context, dir: PathBuf) {
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.error.clear();
        std::thread::spawn(move || {
            let _ = tx.send(install(&dir, download));
            ctx.request_repaint();
        });
    }
}
impl App {
    pub(super) fn setup_dialog(&mut self, ctx: &Context) {
        let Some(setup) = &mut self.setup else { return };
        let mut ready = false;
        let mut dismiss = false;
        if let Some(rx) = &setup.rx {
            match rx.try_recv() {
                Ok(Ok(())) => ready = true,
                Ok(Err(e)) => {
                    setup.error = e;
                    setup.rx = None
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    setup.error = "安装中断，请重试".into();
                    setup.rx = None
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        let result = Modal::new(Id::new("models")).show(ctx, |ui| {
            ui.set_max_width(414.);
            ui.heading("安装中文语音模型");
            ui.label(concat!(
                "首次使用需要 zh.tzf 和 silero_vad.onnx。点击下载后将从 ",
                "Hugging Face 获取约 37.4 MiB 的模型，校验通过后即可离线使用。"
            ));
            let dir = user_dir();
            if let Some(path) = &dir {
                ui.label(format!("安装目录  {}", path.display()));
            }
            ui.label(concat!(
                "离线安装可将两个解压后的文件放在程序旁的 models 文件夹，",
                "或通过 MODEL_DIR 指定目录。"
            ));
            if !setup.error.is_empty() {
                ui.colored_label(ui.visuals().error_fg_color, &setup.error);
            }
            if setup.rx.is_some() {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("正在下载并校验模型…");
                });
            } else {
                ui.horizontal(|ui| {
                    if let Some(dir) = dir {
                        if ui.button("下载并安装").clicked() {
                            setup.begin(ctx.clone(), dir)
                        }
                    }
                    if ui.button("重新检测").clicked() {
                        ready = locate().is_some();
                        if !ready {
                            setup.error = "未找到完整的两个模型文件。".into()
                        }
                    }
                    dismiss = ui.button("稍后").clicked();
                });
            }
        });
        if ready {
            let file = self.setup.take().unwrap().file;
            if file.is_some() {
                self.request(ctx, file)
            } else {
                self.notify(ctx, "模型已就绪，可以开始听写")
            }
        } else if dismiss || (result.should_close() && setup.rx.is_none()) {
            self.setup = None
        }
    }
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
