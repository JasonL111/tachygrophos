use super::*;
use adw::prelude::*;
use gtk::{
    Align,
    Orientation::{Horizontal, Vertical},
    gdk, gio, glib,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};
mod actions;
mod pane;
use pane::Pane;

const ID: &str = "io.github.JasonL111.Tachygrophos";
const NAME: &str = "Tachygrophos";
const TABS: [&str; 2] = ["dictation", "file"];

fn launch_options(args: impl IntoIterator<Item = std::ffi::OsString>) -> (bool, Option<PathBuf>) {
    let mut recovery = false;
    let mut disabled = false;
    let mut file = None;
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        if arg == "--" {
            file = file.or_else(|| args.next().map(PathBuf::from));
            break;
        } else if arg == "--recovery" {
            recovery = true;
        } else if arg == "--no-recovery" {
            // Old shortcuts remain private even with conflicting flags.
            disabled = true;
        } else if file.is_none() {
            file = Some(PathBuf::from(arg));
        }
    }
    (recovery && !disabled, file)
}

#[test]
fn recovery_requires_explicit_opt_in() {
    let parse = |args: &[&str]| launch_options(args.iter().map(std::ffi::OsString::from));
    let file = || Some(PathBuf::from("会议.wav"));
    assert_eq!(parse(&[]), (false, None));
    assert_eq!(parse(&["会议.wav"]), (false, file()));
    assert_eq!(parse(&["--recovery"]), (true, None));
    assert_eq!(parse(&["--recovery", "会议.wav"]), (true, file()));
    assert_eq!(parse(&["会议.wav", "--recovery"]), (true, file()));
    assert_eq!(parse(&["--no-recovery", "会议.wav"]), (false, file()));
    assert_eq!(parse(&["--no-recovery", "--recovery"]), (false, None));
    assert_eq!(
        parse(&["--", "--recovery"]),
        (false, Some("--recovery".into()))
    );
}

pub fn run() -> glib::ExitCode {
    gio::resources_register_include!("icons.gresource").expect("embedded icons");
    glib::set_application_name(NAME);
    glib::set_prgname(Some(ID));
    let app = adw::Application::builder()
        .application_id(ID)
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    // Signals are weak. Keep a single owner for the lifetime of the main loop.
    let owner = Rc::new(RefCell::new(None::<Rc<Ui>>));
    app.connect_activate(glib::clone!(
        #[weak]
        owner,
        move |app| {
            if let Some(ui) = owner.borrow().as_ref() {
                ui.window.present();
                return;
            }
            let (recovery, file) = launch_options(std::env::args_os().skip(1));
            let ui = Ui::new(app, recovery);
            owner.replace(Some(ui.clone()));
            ui.window.present();
            if file.is_some() {
                ui.request(file);
            } else if models::locate().is_none() && !ui.state.borrow().pages.iter().any(|p| p.dirty)
            {
                ui.setup(None);
            }
        }
    ));
    app.run_with_args(&[NAME])
}

struct Ui {
    window: adw::ApplicationWindow,
    overlay: adw::ToastOverlay,
    stack: adw::ViewStack,
    switcher: adw::ViewSwitcher,
    narrow: adw::ViewSwitcherBar,
    small_title: adw::WindowTitle,
    language: gtk::MenuButton,
    panes: [Pane; 2],
    state: RefCell<App>,
    syncing: Cell<bool>,
    installing: Cell<bool>,
    banners: [adw::Banner; 2],
}

impl Ui {
    fn new(application: &adw::Application, recovery: bool) -> Rc<Self> {
        let window = adw::ApplicationWindow::builder()
            .application(application)
            .title(NAME)
            .default_width(760)
            .default_height(550)
            .width_request(320)
            .height_request(340)
            .build();
        window.set_icon_name(Some(ID));
        let overlay = adw::ToastOverlay::new();
        let toolbar = adw::ToolbarView::new();
        let header = adw::HeaderBar::new();
        let stack = adw::ViewStack::new();
        let mut state = App::default();
        if recovery {
            state.restore()
        }
        let panes = std::array::from_fn(|i| {
            Pane::new(
                i == 1,
                state.store.is_some()
                    && !matches!(state.pages[i].recovery, Recovery::Unreadable(_)),
            )
        });
        for (i, (title, icon)) in [
            ("听写", "audio-input-microphone-symbolic"),
            ("音频文件", "audio-x-generic-symbolic"),
        ]
        .iter()
        .enumerate()
        {
            stack.add_titled_with_icon(&panes[i].root, Some(TABS[i]), title, icon);
        }
        stack.set_visible_child_name(TABS[state.tab]);
        let switcher = adw::ViewSwitcher::builder()
            .stack(&stack)
            .policy(adw::ViewSwitcherPolicy::Wide)
            .build();
        let narrow = adw::ViewSwitcherBar::builder().stack(&stack).build();
        let title = gtk::Stack::new();
        title.set_hhomogeneous(false);
        title.add_named(&switcher, Some("wide"));
        let small_title = adw::WindowTitle::new("听写", "");
        title.add_named(&small_title, Some("small"));
        header.set_title_widget(Some(&title));
        let bp = adw::Breakpoint::new(adw::BreakpointCondition::parse("max-width: 580sp").unwrap());
        bp.add_setter(&title, "visible-child-name", Some(&"small".to_value()));
        bp.add_setter(&narrow, "reveal", Some(&true.to_value()));
        window.add_breakpoint(bp);

        let lang = gio::Menu::new();
        lang.append(Some("简体中文"), Some("win.script::simplified"));
        lang.append(Some("繁體中文"), Some("win.script::traditional"));
        let language = gtk::MenuButton::builder()
            .label("简体")
            .always_show_arrow(true)
            .menu_model(&lang)
            .tooltip_text("转写文字")
            .build();
        language.add_css_class("flat");
        header.pack_start(&language);
        let menu = gio::Menu::new();
        let files = gio::Menu::new();
        files.append(Some("打开音频…"), Some("win.open"));
        files.append(Some("导出文本…"), Some("win.save"));
        menu.append_section(None, &files);
        let help = gio::Menu::new();
        help.append(Some("模型与隐私"), Some("win.info"));
        help.append(Some("键盘快捷键"), Some("win.keys"));
        help.append(Some("关于 Tachygrophos"), Some("win.about"));
        menu.append_section(None, &help);
        let primary = gtk::MenuButton::builder()
            .icon_name("open-menu-symbolic")
            .tooltip_text("主菜单")
            .primary(true)
            .menu_model(&menu)
            .build();
        header.pack_end(&primary);
        toolbar.add_top_bar(&header);
        if !state.recovery_error.is_empty() {
            let b = adw::Banner::new(&state.recovery_error);
            b.set_revealed(true);
            toolbar.add_top_bar(&b);
        }
        let banners = std::array::from_fn(|_| {
            let b = adw::Banner::new("");
            toolbar.add_top_bar(&b);
            b
        });
        overlay.set_child(Some(&stack));
        toolbar.set_content(Some(&overlay));
        toolbar.add_bottom_bar(&narrow);
        window.set_content(Some(&toolbar));
        let ui = Rc::new(Self {
            window,
            overlay,
            stack,
            switcher,
            narrow,
            small_title,
            language,
            panes,
            state: RefCell::new(state),
            syncing: Cell::new(false),
            installing: Cell::new(false),
            banners,
        });
        ui.bind(application);
        ui.render();
        ui
    }
    fn toast(&self, text: &str) {
        let pane = &self.panes[self.state.borrow().tab];
        let overlay = if pane.root.visible_child_name().as_deref() == Some("text") {
            &pane.notifications
        } else {
            &self.overlay
        };
        overlay.add_toast(adw::Toast::builder().title(text).timeout(3).build())
    }
    fn render(&self) {
        self.syncing.set(true);
        let mut state = self.state.borrow_mut();
        let busy = state.job.is_some();
        for (i, page) in state.pages.iter().enumerate() {
            let active = state.tab == i;
            if busy && !active {
                continue;
            }
            self.panes[i].update(
                page,
                if active { state.job.as_ref() } else { None },
                if active { &state.draft } else { "" },
            );
            let banner = &self.banners[i];
            let (msg, retry) = match &page.recovery {
                Recovery::Active => {
                    banner.set_revealed(false);
                    continue;
                }
                Recovery::WriteError(m) => (m, Some("重试保存")),
                Recovery::Unreadable(m) => (m, None),
                Recovery::Cleanup(m) => (m, Some("重试清理")),
            };
            banner.set_title(msg);
            banner.set_button_label(retry);
            banner.set_revealed(true);
        }
        self.switcher.set_sensitive(!busy);
        self.narrow.set_sensitive(!busy);
        self.language.set_sensitive(!busy);
        let lang = if state.traditional {
            "繁體"
        } else {
            "简体"
        };
        if self.language.label().as_deref() != Some(lang) {
            self.language.set_label(lang);
        }
        self.small_title
            .set_title(if state.tab == 0 { "听写" } else { "文件" });
        self.stack.set_visible_child_name(TABS[state.tab]);
        let page = &state.pages[state.tab];
        let can_stop = state.job.as_ref().is_some_and(|j| !j.stop.load(Relaxed));
        for (name, enabled) in [
            ("stop", can_stop),
            ("save", !busy && !page.text.is_empty()),
            ("open", !busy),
            ("record", !busy || (state.tab == 0 && can_stop)),
            (
                "copy",
                state.job.as_ref().is_none_or(|j| j.started)
                    && (!page.text.is_empty() || !state.draft.is_empty()),
            ),
        ] {
            if let Some(a) = self
                .window
                .lookup_action(name)
                .and_downcast::<gio::SimpleAction>()
            {
                a.set_enabled(enabled)
            }
        }
        let error = std::mem::take(&mut state.error);
        let toast = state.toast.take();
        drop(state);
        self.syncing.set(false);
        if let Some(text) = toast {
            self.toast(&text)
        }
        if !error.is_empty() {
            self.error("无法完成转写", &error)
        }
    }
    fn request(self: &Rc<Self>, path: Option<PathBuf>) {
        if self.state.borrow().job.is_some() || self.installing.get() {
            return;
        }
        if models::locate().is_none() {
            self.setup(path);
            return;
        }
        let i = path.is_some() as usize;
        if !self.state.borrow().pages[i].text.is_empty() {
            let d = adw::AlertDialog::new(
                Some("替换现有文字？"),
                Some(if i == 0 {
                    "新听写会替换当前听写文本。请先导出需要保留的文字。"
                } else {
                    "新结果会替换音频文件页的文字。请先导出需要保留的文字。"
                }),
            );
            d.add_response("cancel", "取消");
            d.add_response("replace", "替换");
            d.set_response_appearance("replace", adw::ResponseAppearance::Destructive);
            d.set_close_response("cancel");
            d.connect_response(
                Some("replace"),
                glib::clone!(
                    #[weak(rename_to=ui)]
                    self,
                    move |_, _| ui.start(path.clone())
                ),
            );
            d.present(Some(&self.window));
        } else {
            self.start(path)
        }
    }
    fn start(self: &Rc<Self>, path: Option<PathBuf>) {
        let Some(dir) = models::locate() else {
            self.setup(path);
            return;
        };
        self.state.borrow_mut().start(path, dir);
        self.render();
        self.panes[self.state.borrow().tab].stop.grab_focus();
        glib::timeout_add_local(
            Duration::from_millis(40),
            glib::clone!(
                #[weak(rename_to=ui)]
                self,
                #[upgrade_or]
                glib::ControlFlow::Break,
                move || {
                    ui.state.borrow_mut().poll();
                    ui.render();
                    if ui.state.borrow().job.is_some() {
                        glib::ControlFlow::Continue
                    } else {
                        glib::ControlFlow::Break
                    }
                }
            ),
        );
    }
    fn stop(&self) {
        if let Some(j) = &self.state.borrow().job {
            j.stop.store(true, Relaxed);
        }
        self.render();
    }
}
