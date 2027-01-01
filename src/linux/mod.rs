mod audio;
mod recovery;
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
            app.restore(ctx);
            if let Some(p) = std::env::args_os().nth(1) {
                app.request(ctx, Some(p.into()))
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
    chars: usize,
    edited: bool,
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
    store: Option<recovery::Store>,
    recovery_error: String,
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
    fn restore(&mut self, ctx: &Context) {
        let result = (|| -> std::io::Result<()> {
            let store = recovery::Store::open()?;
            for (i, page) in self.pages.iter_mut().enumerate() {
                page.text = store.read(i)?;
                if !page.text.is_empty() {
                    page.dirty = true;
                    page.chars = page.text.chars().count();
                    if i == 1 {
                        page.source = "恢复的文件转写".into()
                    }
                }
            }
            self.store = Some(store);
            Ok(())
        })();
        if let Err(e) = result {
            self.recovery_error = format!("无法启用异常恢复 · {e}")
        }
        if let Some(i) = self.pages.iter().position(|p| p.dirty) {
            self.tab = i;
            self.notify(ctx, "已恢复未导出的文字，请核对末句");
        }
    }
    fn checkpoint(&mut self, i: usize, keep: usize) {
        if let Some(store) = &self.store {
            let page = &self.pages[i];
            let result = if !page.dirty {
                store.clear(i)
            } else {
                let mut tail = page.text[keep..].to_owned();
                if self.tab == i {
                    tail.push_str(&self.draft)
                }
                store.write(i, keep, &tail)
            };
            if let Err(e) = result {
                self.recovery_error = format!("恢复文件写入失败 · {e}");
            }
        }
    }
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
                if let Some(path) = path {
                    let model = tinyasr_gui::load(&dir)?;
                    audio::file(&path, &model, lang, &stop, &emit)
                } else {
                    audio::mic(&dir, lang, &stop, &emit)
                }
            }))
            .unwrap_or_else(|_| Err("转写中断，请检查文件和模型".into()));
            emit(Update::Done(res));
        });
    }
    fn poll(&mut self, ctx: &Context) {
        let Some(j) = &mut self.job else { return };
        let i = self.tab;
        let page = &mut self.pages[i];
        let mut keep = page.text.len();
        let mut changed = false;
        let mut done = None;
        while let Ok(update) = j.rx.try_recv() {
            match update {
                Update::Ready => j.ready = true,
                Update::Tick(n, x) => {
                    j.frames = n;
                    j.level = x.max(j.level * 0.74)
                }
                Update::Done(result) => {
                    done = Some(result);
                    break;
                }
                change => {
                    if !j.started {
                        if matches!(&change,Update::Draft(s)|Update::Commit(s) if s.is_empty()) {
                            continue;
                        }
                        page.text.clear();
                        page.chars = 0;
                        keep = 0;
                        j.started = true
                    }
                    page.dirty = true;
                    changed = true;
                    match change {
                        Update::Commit(delta) => {
                            page.chars += delta.chars().count();
                            page.text.push_str(&delta);
                            self.draft.clear()
                        }
                        Update::Replace(s) => {
                            page.chars = s.chars().count();
                            page.text = s;
                            keep = 0;
                            self.draft.clear()
                        }
                        Update::Draft(s) => self.draft = s,
                        _ => unreachable!(),
                    }
                }
            }
        }
        if let Some(result) = done {
            let cancelled = j.stop.load(Relaxed) && i == 1;
            if !j.started {
                page.source.clear()
            } else {
                page.chars += self.draft.chars().count();
                page.text.push_str(&self.draft);
                self.draft.clear();
                // Compact once at task completion, including any outstanding draft.
                keep = 0;
                changed = true
            }
            self.job = None;
            if let Err(e) = result {
                self.error = e
            } else if cancelled {
                self.notify(ctx, "已取消转写")
            }
        }
        if changed {
            self.checkpoint(i, keep)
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
                            self.checkpoint(self.tab, 0);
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
                        if let Some(store) = &self.store {
                            for i in 0..2 {
                                if let Err(e) = store.clear(i) {
                                    self.recovery_error = format!("无法清除恢复文件 · {e}");
                                    self.closing = false;
                                    return;
                                }
                            }
                        }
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

impl Page {
    fn preview(&self) -> &str {
        let start = self
            .text
            .ceil_char_boundary(self.text.len().saturating_sub(8192));
        &self.text[start..]
    }
}

#[cfg(test)]
mod stress {
    use super::*;

    #[test]
    fn partial_updates_preserve_long_transcript() {
        let ctx = Context::default();
        let (tx, rx) = mpsc::channel();
        let mut app = App {
            job: Some(Job {
                rx,
                stop: Arc::new(AtomicBool::new(false)),
                ready: true,
                frames: 0,
                level: 0.,
                started: false,
            }),
            ..App::default()
        };
        tx.send(Update::Commit("文字".repeat(50_000))).unwrap();
        app.poll(&ctx);
        let buffer = app.pages[0].text.as_ptr();
        for i in 0..10_000 {
            tx.send(Update::Draft(format!("临时句{i}"))).unwrap();
            app.poll(&ctx);
            assert_eq!(app.pages[0].text.as_ptr(), buffer);
            assert!(app.pages[0].preview().len() <= 8192);
            assert_eq!(app.pages[0].chars, 100_000);
        }
        tx.send(Update::Commit("定稿".into())).unwrap();
        tx.send(Update::Done(Ok(()))).unwrap();
        app.poll(&ctx);
        assert!(app.draft.is_empty());
        assert_eq!(app.pages[0].chars, 100_002);
        assert_eq!(app.pages[0].text, "文字".repeat(50_000) + "定稿");
    }
}
