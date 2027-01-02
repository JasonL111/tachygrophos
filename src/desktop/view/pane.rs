use super::*;
use gtk::gdk_pixbuf::PixbufLoader;
use std::collections::VecDeque;

pub(super) struct Pane {
    pub root: gtk::Stack,
    pub stop: gtk::Button,
    pub notifications: adw::ToastOverlay,
    pub buffer: gtk::TextBuffer,
    primary: gtk::Button,
    copy: gtk::Button,
    editor: gtk::TextView,
    status: gtk::Label,
    count: gtk::Label,
    waiting: gtk::Label,
    wave: gtk::DrawingArea,
    levels: Rc<RefCell<VecDeque<f32>>>,
    scroller: gtk::ScrolledWindow,
    provisional: gtk::TextTag,
    revision: Cell<Option<u64>>,
    fixed: Cell<i32>,
    fixed_bytes: Cell<usize>,
    replacements: Cell<u64>,
    live: Cell<bool>,
    file: bool,
}

fn art(file: bool) -> gtk::Widget {
    let data = if file {
        include_bytes!("../art/file.svg").as_slice()
    } else {
        include_bytes!("../art/mic.svg").as_slice()
    };
    let texture = (|| {
        let loader = PixbufLoader::with_type("svg").ok()?;
        loader.set_size(512, 288);
        loader.write(data).ok()?;
        loader.close().ok()?;
        Some(gdk::Texture::for_pixbuf(&loader.pixbuf()?))
    })();
    let Some(texture) = texture else {
        let image = gtk::Image::from_icon_name(if file {
            "audio-x-generic-symbolic"
        } else {
            "audio-input-microphone-symbolic"
        });
        image.set_pixel_size(96);
        return image.upcast();
    };
    // Allocate logical pixels independently of the high-resolution texture.
    let frame = gtk::Overlay::new();
    frame.set_size_request(256, 144);
    frame.set_halign(Align::Center);
    frame.add_overlay(&gtk::Picture::for_paintable(&texture));
    frame.upcast()
}
fn intro(file: bool, recovery: bool) -> gtk::ScrolledWindow {
    let contents = gtk::Box::new(Vertical, 0);
    contents.set_valign(Align::Center);
    contents.set_margin_top(20);
    contents.set_margin_bottom(24);
    contents.append(&art(file));
    let heading = gtk::Label::new(Some(if file {
        "转写音频文件"
    } else {
        "语音听写"
    }));
    heading.add_css_class("title-1");
    heading.set_margin_top(18);
    contents.append(&heading);
    let desc = gtk::Label::new(Some(if file {
        "将音频文件拖到这里，或从设备中选择文件"
    } else {
        "使用麦克风实时转写，语音仅在本机处理"
    }));
    desc.add_css_class("dim-label");
    desc.set_wrap(true);
    desc.set_justify(gtk::Justification::Center);
    desc.set_margin_top(8);
    desc.set_margin_start(16);
    desc.set_margin_end(16);
    contents.append(&desc);
    let button = gtk::Button::builder()
        .label(if file {
            "选择音频…"
        } else {
            "开始听写"
        })
        .action_name(if file { "win.open" } else { "win.record" })
        .halign(Align::Center)
        .margin_top(24)
        .build();
    button.add_css_class("suggested-action");
    button.add_css_class("pill");
    contents.append(&button);
    if recovery {
        let hint = gtk::Button::builder()
            .label("未导出的文字将以明文保存在本机")
            .action_name("win.info")
            .tooltip_text("模型与隐私")
            .halign(Align::Center)
            .margin_top(10)
            .build();
        hint.add_css_class("flat");
        hint.add_css_class("caption");
        hint.add_css_class("dim-label");
        contents.append(&hint);
    }
    gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .child(&contents)
        .build()
}
fn margins(w: &impl IsA<gtk::Widget>, v: i32, h: i32) {
    w.set_margin_start(h);
    w.set_margin_end(h);
    w.set_margin_top(v);
    w.set_margin_bottom(v)
}
const DRAFT_OPACITY: f32 = 0.6;

fn text_color(editor: &gtk::TextView, opacity: f32) -> gdk::RGBA {
    let mut color = editor.color();
    color.set_alpha(color.alpha() * opacity);
    color
}

impl Pane {
    // Each commit owns a short-lived tag so adjacent commits can animate
    // independently. GTK tracks its range even if the next draft changes.
    fn fade_commit(&self, start: i32) {
        if start >= self.buffer.char_count() {
            return;
        }
        let tag = gtk::TextTag::new(None);
        let table = self.buffer.tag_table();
        table.add(&tag);
        tag.set_foreground_rgba(Some(&text_color(&self.editor, DRAFT_OPACITY)));
        self.buffer.apply_tag(
            &tag,
            &self.buffer.iter_at_offset(start),
            &self.buffer.end_iter(),
        );
        let target = adw::CallbackAnimationTarget::new(glib::clone!(
            #[weak(rename_to = editor)]
            self.editor,
            #[strong]
            tag,
            move |opacity| tag.set_foreground_rgba(Some(&text_color(&editor, opacity as f32)))
        ));
        // Libadwaita skips to the end when system animations are disabled.
        let animation =
            adw::TimedAnimation::new(&self.editor, DRAFT_OPACITY.into(), 1., 180, target);
        animation.connect_done(move |_| table.remove(&tag));
        animation.play();
    }

    pub(super) fn new(file: bool, recovery: bool) -> Self {
        let root = gtk::Stack::builder()
            .transition_type(gtk::StackTransitionType::Crossfade)
            .build();
        root.add_named(&intro(file, recovery), Some("empty"));
        let content = gtk::Box::new(Vertical, 12);
        margins(&content, 16, 16);
        let info = gtk::Box::new(Horizontal, 10);
        let status = gtk::Label::builder()
            .hexpand(true)
            .xalign(0.)
            .ellipsize(gtk::pango::EllipsizeMode::Middle)
            .build();
        status.add_css_class("heading");
        let count = gtk::Label::new(None);
        count.add_css_class("dim-label");
        let levels = Rc::new(RefCell::new(VecDeque::<f32>::new()));
        let wave = gtk::DrawingArea::builder()
            .content_width(66)
            .content_height(30)
            .build();
        wave.add_css_class("error");
        wave.set_draw_func(glib::clone!(
            #[strong]
            levels,
            move |area, cr, _, h| {
                let color = area.color();
                cr.set_source_rgba(
                    color.red() as f64,
                    color.green() as f64,
                    color.blue() as f64,
                    1.,
                );
                cr.set_line_width(3.);
                cr.set_line_cap(gtk::cairo::LineCap::Round);
                for (i, sample) in levels.borrow().iter().enumerate() {
                    let x = 3. + 5. * (i as f64);
                    let mid = h as f64 / 2.;
                    let size = 0.5 + 11. * (sample.sqrt() as f64);
                    cr.move_to(x, mid - size);
                    cr.line_to(x, mid + size);
                }
                let _ = cr.stroke();
            }
        ));
        info.append(&wave);
        info.append(&status);
        info.append(&count);
        content.append(&info);

        let editor = gtk::TextView::builder()
            .wrap_mode(gtk::WrapMode::WordChar)
            .top_margin(16)
            .bottom_margin(16)
            .left_margin(18)
            .right_margin(18)
            .pixels_above_lines(3)
            .pixels_below_lines(3)
            .pixels_inside_wrap(6)
            .accepts_tab(false)
            .build();
        editor.add_css_class("transcript");
        editor.update_property(&[gtk::accessible::Property::Label(if file {
            "文件转写文本"
        } else {
            "听写文本"
        })]);
        let buffer = editor.buffer();
        let provisional = gtk::TextTag::builder().name("draft").build();
        buffer.tag_table().add(&provisional);
        let scroller = gtk::ScrolledWindow::builder()
            .vexpand(true)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&editor)
            .build();
        let panel = gtk::Overlay::new();
        panel.set_child(Some(&scroller));

        let waiting = gtk::Label::builder()
            .halign(Align::Start)
            .valign(Align::Start)
            .margin_start(18)
            .margin_top(20)
            .can_target(false)
            .build();
        waiting.add_css_class("accent");
        panel.add_overlay(&waiting);
        let notifications = adw::ToastOverlay::new();
        notifications.add_css_class("card");
        notifications.set_overflow(gtk::Overflow::Hidden);
        notifications.set_child(Some(&panel));
        content.append(&notifications);
        let row = gtk::Box::new(Horizontal, 6);
        let primary = gtk::Button::builder()
            .label(if file {
                "打开音频…"
            } else {
                "重新听写"
            })
            .action_name(if file { "win.open" } else { "win.record" })
            .build();
        let stop = gtk::Button::builder()
            .label(if file { "取消转写" } else { "停止听写" })
            .action_name("win.stop")
            .build();
        if file {
            stop.add_css_class("destructive-action");
        } else {
            stop.add_css_class("suggested-action");
        }
        row.append(&primary);
        row.append(&stop);
        let spacer = gtk::Box::new(Horizontal, 0);
        spacer.set_hexpand(true);
        row.append(&spacer);
        let save = gtk::Button::builder()
            .icon_name("document-save-as-symbolic")
            .action_name("win.save")
            .tooltip_text("导出 TXT (Ctrl+S)")
            .build();
        let copy = gtk::Button::builder()
            .label("复制全文")
            .action_name("win.copy")
            .build();
        copy.add_css_class("suggested-action");
        row.append(&save);
        row.append(&copy);
        content.append(&row);
        let clamp = adw::Clamp::builder()
            .maximum_size(860)
            .tightening_threshold(680)
            .child(&content)
            .build();
        root.add_named(&clamp, Some("text"));
        Self {
            root,
            notifications,
            stop,
            buffer,
            primary,
            copy,
            editor,
            status,
            count,
            waiting,
            wave,
            levels,
            scroller,
            provisional,
            revision: Cell::new(None),
            fixed: Cell::new(0),
            fixed_bytes: Cell::new(0),
            replacements: Cell::new(0),
            live: Cell::new(false),
            file,
        }
    }
    pub(super) fn update(&self, page: &Page, job: Option<&Job>, draft: &str) {
        let busy = job.is_some();
        let transition = self.live.replace(busy) != busy;
        self.root.set_visible_child_name(
            if busy
                || !page.text.is_empty()
                || (!transition && self.root.visible_child_name().as_deref() == Some("text"))
            {
                "text"
            } else {
                "empty"
            },
        );
        self.stop.set_visible(busy);
        self.primary.set_visible(!busy);
        if transition {
            self.buffer.set_enable_undo(!busy);
            if busy {
                self.copy.remove_css_class("suggested-action")
            } else {
                self.copy.add_css_class("suggested-action")
            }
        }
        self.editor.set_editable(!busy);
        self.editor.set_cursor_visible(!busy);
        self.count.set_label(&format!(
            "{} 字",
            if job.is_some_and(|j| !j.started) {
                0
            } else {
                page.chars + draft.chars().count()
            }
        ));
        self.wave.set_visible(busy && !self.file);
        self.waiting.set_visible(
            job.is_some_and(|j| !j.started || (page.text.is_empty() && draft.is_empty())),
        );
        if let Some(j) = job {
            let t = j.frames / 16000;
            let title = if j.stop.load(Relaxed) {
                "正在结束"
            } else if !j.ready {
                "正在准备…"
            } else if self.file {
                "已处理"
            } else {
                "正在听写"
            };
            self.status
                .set_label(&format!("{title}   {:02}:{:02}", t / 60, t % 60));
            self.waiting.set_label(if self.file {
                "正在转写音频…"
            } else if !j.ready {
                "正在打开麦克风…"
            } else {
                "请开始说话…"
            });

            if !self.file {
                let mut levels = self.levels.borrow_mut();
                if transition {
                    levels.clear()
                }
                if levels.len() == 13 {
                    levels.pop_front();
                }
                levels.push_back(j.level.min(1.));
                self.wave.queue_draw();
            }
        } else {
            self.status.set_label(if !self.file {
                "听写文本"
            } else if page.source.is_empty() {
                "转写文本"
            } else {
                &page.source
            });
        }
        if transition || self.revision.get() != Some(page.revision) {
            self.revision.set(Some(page.revision));
            let old = self.fixed.get();
            let had_draft = self.buffer.char_count() > old && !self.file;
            if !busy {
                // Stopping can commit the last draft in the same poll as Done.
                if !transition
                    || had_draft
                    || old == 0
                    || self.fixed_bytes.get() != page.text.len()
                    || self.replacements.get() != page.replacements
                {
                    self.buffer.set_text(&page.text);
                    if transition && had_draft {
                        self.fade_commit(old);
                    }
                }
                self.buffer.place_cursor(&self.buffer.start_iter());
            } else if let Some(job) = job {
                if self.replacements.replace(page.replacements) != page.replacements || transition {
                    self.buffer.set_text("");
                    self.fixed_bytes.set(0);
                    self.fixed.set(0)
                }
                if job.started {
                    // Only replace the uncertain suffix. Keep the rest scrollable and selectable.
                    let adj = self.scroller.vadjustment();
                    let follow = adj.value() + adj.page_size() >= adj.upper() - 24.;
                    let offset = self.fixed.get();
                    let mut from = self.buffer.iter_at_offset(offset);
                    self.buffer.delete(&mut from, &mut self.buffer.end_iter());
                    let delta = &page.text[self.fixed_bytes.replace(page.text.len())..];
                    self.buffer.insert(&mut self.buffer.end_iter(), delta);
                    self.fixed.set(self.buffer.char_count());
                    if had_draft && !transition {
                        self.fade_commit(old);
                    }
                    self.provisional
                        .set_foreground_rgba(Some(&text_color(&self.editor, DRAFT_OPACITY)));
                    self.buffer.insert_with_tags(
                        &mut self.buffer.end_iter(),
                        draft,
                        &[&self.provisional],
                    );
                    if follow {
                        self.editor
                            .scroll_to_iter(&mut self.buffer.end_iter(), 0., false, 0., 1.);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires a GTK display"]
    fn live_buffer_tracks_unicode_commits_replacements_and_final_text() {
        adw::init().unwrap();
        let pane = Pane::new(false, false);
        let window = gtk::Window::builder().child(&pane.root).build();
        let settings = window.settings();
        let original = settings.is_gtk_enable_animations();
        settings.set_gtk_enable_animations(true);
        window.present();
        let (tx, rx) = mpsc::channel();
        let mut state = App {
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
        let mut check = |update, expected: &str| {
            tx.send(update).unwrap();
            state.poll();
            pane.update(&state.pages[0], state.job.as_ref(), &state.draft);
            let buf = &pane.buffer;
            assert_eq!(buf.text(&buf.start_iter(), &buf.end_iter(), true), expected);
            assert_eq!(pane.editor.is_editable(), state.job.is_none());
        };
        check(Update::Commit("今天".into()), "今天");
        check(Update::Draft("好".into()), "今天好");
        assert!(!pane.provisional.is_underline_set());
        assert!(!pane.buffer.start_iter().has_tag(&pane.provisional));
        assert!(pane.buffer.iter_at_offset(2).has_tag(&pane.provisional));
        let draft = pane.provisional.foreground_rgba().unwrap();
        let normal = pane.editor.color();
        assert_eq!(
            (draft.red(), draft.green(), draft.blue()),
            (normal.red(), normal.green(), normal.blue())
        );
        assert!((draft.alpha() - normal.alpha() * 0.6).abs() < 0.001);
        check(Update::Draft("真好".into()), "今天真好");
        check(Update::Commit("真好".into()), "今天真好");
        assert!(pane.buffer.start_iter().tags().is_empty());
        let tags = pane.buffer.iter_at_offset(2).tags();
        assert_eq!(tags.len(), 1);
        assert_ne!(tags[0], pane.provisional);
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        while pane.buffer.tag_table().size() > 1 {
            assert!(std::time::Instant::now() < deadline, "fade did not finish");
            glib::MainContext::default().iteration(false);
            std::thread::sleep(Duration::from_millis(2));
        }
        settings.set_gtk_enable_animations(false);
        check(Update::Replace("晴".into()), "晴");
        check(Update::Draft("天".into()), "晴天");
        check(Update::Done(Ok(())), "晴天");
        assert!(pane.buffer.iter_at_offset(1).tags().is_empty());
        assert_eq!(pane.buffer.tag_table().size(), 1);
        settings.set_gtk_enable_animations(original);
        window.destroy();
    }
}
