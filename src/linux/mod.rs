mod audio;
mod view;
use audio::Update;
use eframe::egui::{self, *};
use egui_file_dialog::FileDialog;
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc::{self, Receiver},
    },
    time::{Duration, Instant},
};

fn fonts(ctx: &Context) -> bool {
    let mut fonts = FontDefinitions::default();
    let mut candidates = vec![];
    if let Ok(o) = std::process::Command::new("fc-match")
        .args([
            "-f",
            "%{file}\n%{index}",
            "sans-serif:lang=zh-cn:charset=4e2d",
        ])
        .output()
    {
        let s = String::from_utf8_lossy(&o.stdout);
        if let Some((path, i)) = s.split_once('\n') {
            candidates.push((PathBuf::from(path), i.parse::<u32>().unwrap_or(0) & 65535))
        }
    }
    for p in [
        "/usr/share/fonts/truetype/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/truetype/NotoSansCJKsc-Regular.otf",
    ] {
        candidates.push((p.into(), if p.ends_with(".ttc") { 2 } else { 0 }));
    }
    for (p, index) in candidates {
        let Ok(data) = std::fs::read(p) else { continue };
        if !matches!(data.get(..4), Some(b"ttcf" | b"OTTO" | b"\x00\x01\x00\x00")) {
            continue;
        }
        let mut f = FontData::from_owned(data);
        f.index = index;
        fonts.font_data.insert("CJK".into(), Arc::new(f));
        for family in fonts.families.values_mut() {
            family.push("CJK".into())
        }
        ctx.set_fonts(fonts);
        return true;
    }
    false
}
pub fn run() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_inner_size([760., 530.])
            .with_min_inner_size([480., 390.])
            .with_decorations(false)
            .with_app_id("io.github.tinyasr.Gui"),
        ..Default::default()
    };
    eframe::run_native(
        "TinyASR",
        options,
        Box::new(|cc| {
            let ctx = &cc.egui_ctx;
            let has_font = fonts(ctx);
            ctx.set_theme(ThemePreference::System);
            ctx.all_styles_mut(|s| {
                let fg = if s.visuals.dark_mode {
                    Color32::from_gray(240)
                } else {
                    Color32::from_gray(36)
                };
                s.visuals.widgets.noninteractive.fg_stroke.color = fg;
                s.visuals.widgets.inactive.fg_stroke.color = fg;
                s.visuals.widgets.hovered.fg_stroke.color = fg;
                s.spacing.button_padding = vec2(12., 7.);
                s.spacing.item_spacing = vec2(8., 8.);
                s.visuals.button_frame = true;
                for w in [
                    &mut s.visuals.widgets.inactive,
                    &mut s.visuals.widgets.hovered,
                    &mut s.visuals.widgets.active,
                ] {
                    w.corner_radius = 8.into();
                    w.bg_stroke = Stroke::NONE;
                }
                for t in [TextStyle::Body, TextStyle::Button] {
                    s.text_styles.insert(t, FontId::proportional(15.));
                }
                s.visuals.selection.bg_fill = Color32::from_rgb(28, 113, 216);
            });
            let mut app = App::default();
            if !has_font {
                app.error =
                    "Install a Chinese font (Noto Sans CJK) and fontconfig, then restart.".into()
            }
            if let Some(p) = std::env::args_os().nth(1) {
                app.start(ctx, Some(p.into()))
            }
            Ok(Box::new(app))
        }),
    )
}

#[derive(Default)]
struct Page {
    text: String,
    source: String,
    dirty: bool,
}
struct Job {
    rx: Receiver<Update>,
    stop: Arc<AtomicBool>,
    ready: bool,
    frames: usize,
    level: f32,
    started: bool,
}
#[derive(Default)]
struct App {
    pages: [Page; 2],
    tab: usize,
    traditional: bool,
    job: Option<Job>,
    draft: String,
    dialog: Option<(FileDialog, bool)>,
    error: String,
    toast: Option<(String, Instant)>,
    closing: bool,
    approved: bool,
    pending: Option<Option<PathBuf>>,
}
impl App {
    fn notify(&mut self, ctx: &Context, s: &str) {
        self.toast = Some((s.into(), Instant::now() + Duration::from_secs(2)));
        ctx.request_repaint_after(Duration::from_secs(2));
    }
    fn choose(&mut self, save: bool) {
        let mut d = FileDialog::new()
            .default_size(vec2(630., 410.))
            .default_file_name("转写.txt");
        let l = d.labels_mut();
        macro_rules! labels{($($k:ident=$v:literal),*)=>{$(l.$k=$v.into();)*}}
        labels!(
            title_select_file = "导入音频",
            title_save_file = "导出文本",
            open_button = "打开",
            save_button = "保存",
            cancel_button = "取消",
            cancel = "取消",
            overwrite = "替换",
            reload = "刷新",
            working_directory = "工作目录",
            show_hidden = "显示隐藏文件",
            heading_pinned = "固定",
            heading_places = "位置",
            heading_devices = "设备",
            home_dir = "主目录",
            documents_dir = "文档",
            desktop_dir = "桌面",
            downloads_dir = "下载",
            audio_dir = "音乐",
            pictures_dir = "图片",
            videos_dir = "视频",
            selected_file = "文件",
            file_name = "文件名",
            file_filter_all_files = "所有文件",
            save_extension_any = "任意格式",
            overwrite_file_modal_text = "文件已存在，确定替换吗？"
        );
        d.config_mut().as_modal = true;
        d.config_mut().show_devices = false;
        if let Some(home) = std::env::var_os("HOME") {
            d.config_mut().initial_directory = home.into();
        }

        if save {
            d.save_file()
        } else {
            d.pick_file()
        }
        self.dialog = Some((d, save));
    }
    fn request(&mut self, ctx: &Context, path: Option<PathBuf>) {
        if self.job.is_some() {
            return;
        }
        if !self.pages[path.is_some() as usize].text.is_empty() {
            self.pending = Some(path)
        } else {
            self.start(ctx, path)
        }
    }
    fn start(&mut self, ctx: &Context, path: Option<PathBuf>) {
        self.tab = path.is_some() as usize;
        self.error.clear();
        self.draft.clear();
        self.pages[self.tab].source = path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let (tx, rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        self.job = Some(Job {
            rx,
            stop: stop.clone(),
            ready: false,
            frames: 0,
            level: 0.,
            started: false,
        });
        let lang = if self.traditional {
            "zh-Hant"
        } else {
            "zh-Hans"
        };
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let emit = |event| {
                let _ = tx.send(event);
                ctx.request_repaint();
            };
            let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let dir = std::env::current_exe()
                    .map_err(|e| e.to_string())?
                    .with_file_name("models");
                let model = tinyasr_gui::load(&dir)?;
                if let Some(path) = path {
                    audio::file(&path, &model, lang, &stop, &emit)
                } else {
                    audio::mic(&model, lang, &stop, &emit)
                }
            }))
            .unwrap_or_else(|_| Err("转写中断，请检查文件和模型".into()));
            emit(Update::Done(res));
        });
    }
    fn poll(&mut self, ctx: &Context) {
        let Some(j) = &mut self.job else { return };
        while let Ok(update) = j.rx.try_recv() {
            match update {
                Update::Ready => j.ready = true,
                Update::Tick(n, x) => {
                    j.frames = n;
                    j.level = x.max(j.level * 0.74)
                }
                Update::Text(f, d) => {
                    self.pages[self.tab].dirty = true;
                    self.pages[self.tab].text = f;
                    self.draft = d;
                    j.started = true
                }
                Update::Done(result) => {
                    let cancelled = j.stop.load(Relaxed) && self.tab == 1;
                    if !j.started {
                        self.pages[self.tab].source.clear()
                    }
                    self.job = None;
                    if !self.draft.is_empty() {
                        self.pages[self.tab].text.push_str(&self.draft);
                        self.draft.clear()
                    }
                    if let Err(e) = result {
                        self.error = e
                    } else if cancelled {
                        self.notify(ctx, "已取消转写")
                    }
                    break;
                }
            }
        }
    }
    fn dialogs(&mut self, ctx: &Context) {
        if let Some((d, save)) = &mut self.dialog {
            d.update(ctx);
            if let Some(path) = d.take_picked() {
                let save = *save;
                self.dialog = None;
                if save {
                    match std::fs::write(path, &self.pages[self.tab].text) {
                        Ok(()) => {
                            self.pages[self.tab].dirty = false;
                            self.notify(ctx, "已保存文本")
                        }
                        Err(e) => self.error = e.to_string(),
                    }
                } else {
                    self.request(ctx, Some(path))
                }
            } else if matches!(d.state(), egui_file_dialog::DialogState::Cancelled) {
                self.dialog = None
            }
        }
        if self.closing {
            let response = Modal::new(Id::new("exit")).show(ctx, |ui| {
                ui.heading("关闭 TinyASR？");
                ui.label("正在进行的转写会停止，未导出的文字会丢失。");
                ui.horizontal(|ui| {
                    if ui.button("取消").clicked() {
                        self.closing = false;
                    }
                    if ui
                        .add(
                            Button::new(RichText::new("关闭并丢弃").color(Color32::WHITE))
                                .fill(Color32::from_rgb(192, 28, 40)),
                        )
                        .clicked()
                    {
                        self.approved = true;
                        ctx.send_viewport_cmd(ViewportCommand::Close);
                    }
                });
            });
            if response.should_close() {
                self.closing = false
            }
        } else if self.pending.is_some() {
            let response = Modal::new(Id::new("replace")).show(ctx, |ui| {
                ui.heading("替换当前文字？");
                ui.label("新结果会替换此页的文字，请先保存需要的内容。");
                ui.horizontal(|ui| {
                    if ui.button("取消").clicked() {
                        self.pending = None
                    }
                    if ui.button("继续").clicked() {
                        let path = self.pending.take().unwrap();
                        self.start(ctx, path)
                    }
                });
            });
            if response.should_close() {
                self.pending = None
            }
        }
    }
}
