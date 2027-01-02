use super::*;

const KEYS: [(&str, &str, &str); 8] = [
    ("record", "<Control>r", "开始或停止听写"),
    ("open", "<Control>o", "打开音频"),
    ("save", "<Control>s", "导出文本"),
    ("copy", "<Control><Shift>c", "复制全文"),
    ("dictation", "<Control>1", "切换到听写"),
    ("file", "<Control>2", "切换到音频文件"),
    ("keys", "<Control>question", "键盘快捷键"),
    ("close", "<Control>w", "关闭窗口"),
];

impl Ui {
    pub(super) fn bind(self: &Rc<Self>, app: &adw::Application) {
        let provider = gtk::CssProvider::new();
        provider.load_from_string("textview.transcript { font-size: 1.18em; }");
        gtk::style_context_add_provider_for_display(
            &gtk::prelude::WidgetExt::display(&self.window),
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
        for name in KEYS.iter().map(|e| e.0).chain(["about", "info", "stop"]) {
            let action = gio::SimpleAction::new(name, None);
            action.connect_activate(glib::clone!(
                #[weak(rename_to=ui)]
                self,
                move |_, _| ui.activate(name)
            ));
            self.window.add_action(&action);
        }
        for (name, key, _) in KEYS {
            app.set_accels_for_action(&format!("win.{name}"), &[key])
        }
        app.set_accels_for_action("win.close", &["<Control>w", "<Control>q"]);
        let script = gio::SimpleAction::new_stateful(
            "script",
            Some(glib::VariantTy::STRING),
            &"simplified".to_variant(),
        );
        script.connect_activate(glib::clone!(
            #[weak(rename_to=ui)]
            self,
            move |action, value| {
                if let Some(v) = value {
                    if ui.state.borrow().job.is_some() {
                        return;
                    }
                    action.set_state(v);
                    ui.state.borrow_mut().traditional = v.str() == Some("traditional");
                    ui.render();
                }
            }
        ));
        self.window.add_action(&script);
        self.stack.connect_visible_child_name_notify(glib::clone!(
            #[weak(rename_to=ui)]
            self,
            move |s| {
                if ui.syncing.get() {
                    return;
                }
                if ui.state.borrow().job.is_none() {
                    ui.state.borrow_mut().tab =
                        (s.visible_child_name().as_deref() == Some("file")) as usize;
                }
                ui.render();
            }
        ));
        for i in 0..2 {
            self.panes[i].buffer.connect_changed(glib::clone!(
                #[weak(rename_to=ui)]
                self,
                move |buf| {
                    if ui.syncing.get() {
                        return;
                    }
                    {
                        let mut state = ui.state.borrow_mut();
                        if state.job.is_some() {
                            return;
                        }
                        let page = &mut state.pages[i];
                        page.text = buf.text(&buf.start_iter(), &buf.end_iter(), true).into();
                        page.chars = buf.char_count() as usize;
                        page.dirty = true;
                        state.checkpoint(i, 0);
                    }
                    ui.render();
                }
            ));
            self.banners[i].connect_button_clicked(glib::clone!(
                #[weak(rename_to=ui)]
                self,
                move |_| {
                    let mut s = ui.state.borrow_mut();
                    match s.pages[i].recovery {
                        Recovery::WriteError(_) => s.checkpoint(i, 0),
                        Recovery::Cleanup(_) => {
                            if s.cleanup(i) {
                                s.toast = Some("本地恢复副本已清除".into())
                            }
                        }
                        _ => {}
                    }
                    drop(s);
                    ui.render()
                }
            ));
        }
        let drop = gtk::DropTarget::new(gio::File::static_type(), gdk::DragAction::COPY);
        drop.connect_drop(glib::clone!(
            #[weak(rename_to=ui)]
            self,
            #[upgrade_or]
            false,
            move |_, v, _, _| {
                if ui.state.borrow().job.is_some() || ui.window.visible_dialog().is_some() {
                    return false;
                }
                if let Some(p) = v.get::<gio::File>().ok().and_then(|f| f.path()) {
                    ui.request(Some(p));
                    true
                } else {
                    false
                }
            }
        ));
        self.window.add_controller(drop);
        self.window.connect_close_request(glib::clone!(
            #[weak(rename_to=ui)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_| {
                if ui.state.borrow().needs_close_prompt() {
                    ui.confirm_close();
                    glib::Propagation::Stop
                } else {
                    glib::Propagation::Proceed
                }
            }
        ));
    }
    fn activate(self: &Rc<Self>, name: &str) {
        if self.window.visible_dialog().is_some() {
            return;
        }
        match name {
            "record" => {
                if self.state.borrow().job.is_some() {
                    self.stop()
                } else {
                    self.request(None)
                }
            }
            "stop" => self.stop(),
            "open" | "save" => self.choose(name == "save"),
            "dictation" | "file" => {
                if self.state.borrow().job.is_none() {
                    self.stack.set_visible_child_name(name)
                }
            }
            "copy" => {
                let s = self.state.borrow();
                self.window
                    .clipboard()
                    .set_text(&format!("{}{}", s.pages[s.tab].text, s.draft));
                self.toast("已复制全文");
            }
            "keys" => self.shortcuts(),
            "about" => adw::AboutDialog::builder()
                .application_name(NAME)
                .application_icon(ID)
                .version(env!("CARGO_PKG_VERSION"))
                .developer_name("JasonL111")
                .comments("在本机听写和转写中文音频。语音识别由 TinyASR 提供。")
                .website("https://github.com/JasonL111/tachygrophos")
                .issue_url("https://github.com/JasonL111/tachygrophos/issues")
                .build()
                .present(Some(&self.window)),
            "info" => self.setup(None),
            "close" => self.window.close(),
            _ => {}
        }
    }
    fn confirm_close(self: &Rc<Self>) {
        let mut body = String::from("关闭后，正在进行的转写将停止，未导出的文字将丢失。");
        for p in &self.state.borrow().pages {
            match p.recovery {
                Recovery::Cleanup(_) => body.push_str("\n关闭时将重试清理残留的本地副本。"),
                Recovery::Unreadable(_) => body.push_str("\n无法读取的旧副本会保留。"),
                _ => {}
            }
        }
        let d = adw::AlertDialog::new(Some("丢弃未保存的更改？"), Some(&body));
        d.add_response("cancel", "取消");
        d.add_response("discard", "丢弃并关闭");
        d.set_close_response("cancel");
        d.set_response_appearance("discard", adw::ResponseAppearance::Destructive);
        d.connect_response(
            Some("discard"),
            glib::clone!(
                #[weak(rename_to=ui)]
                self,
                move |_, _| {
                    let mut s = ui.state.borrow_mut();
                    if !s.discard() {
                        drop(s);
                        ui.render();
                        return;
                    }
                    if let Some(job) = s.job.take() {
                        job.stop.store(true, Relaxed)
                    }
                    drop(s);
                    ui.window.destroy();
                }
            ),
        );
        d.present(Some(&self.window))
    }
    fn choose(self: &Rc<Self>, save: bool) {
        let dialog = gtk::FileDialog::builder()
            .modal(true)
            .title(if save { "导出文本" } else { "打开音频" })
            .build();
        if save {
            dialog.set_initial_name(Some("转写.txt"))
        } else {
            let types = gio::ListStore::new::<gtk::FileFilter>();
            let audio = gtk::FileFilter::new();
            audio.set_name(Some("音频文件"));
            for ext in ["wav", "mp3", "flac", "m4a", "ogg", "aac"] {
                audio.add_suffix(ext)
            }
            #[cfg(windows)]
            for ext in ["mp4", "wma"] {
                audio.add_suffix(ext)
            }
            let all = gtk::FileFilter::new();
            all.set_name(Some("所有文件"));
            all.add_pattern("*");
            types.append(&audio);
            types.append(&all);
            dialog.set_filters(Some(&types));
        }
        let ui = self.clone();
        glib::spawn_future_local(async move {
            let result = if save {
                dialog.save_future(Some(&ui.window)).await
            } else {
                dialog.open_future(Some(&ui.window)).await
            };
            match result {
                Ok(f) => {
                    if let Some(path) = f.path() {
                        if save {
                            let res = ui.state.borrow_mut().save_txt(&path);
                            match res {
                                Ok(msg) => ui.toast(msg),
                                Err(e) => ui.error("无法导出文本", &e.to_string()),
                            }
                            ui.render()
                        } else {
                            ui.request(Some(path))
                        }
                    } else {
                        ui.error("无法使用此位置", "请选择本地文件。")
                    }
                }
                Err(e)
                    if e.matches(gtk::DialogError::Dismissed)
                        || e.matches(gtk::DialogError::Cancelled) => {}
                Err(e) => ui.error("文件操作失败", &e.to_string()),
            }
        });
    }
    pub(super) fn error(&self, title: &str, msg: &str) {
        let d = adw::AlertDialog::new(Some(title), Some(msg));
        d.add_response("close", "关闭");
        d.present(Some(&self.window))
    }
    fn shortcuts(&self) {
        let group = adw::PreferencesGroup::new();
        for (_, key, label) in KEYS {
            let row = adw::ActionRow::builder().title(label).build();
            row.add_suffix(&gtk::ShortcutLabel::new(key));
            group.add(&row)
        }
        let page = adw::PreferencesPage::new();
        page.add(&group);
        let d = adw::PreferencesDialog::builder()
            .title("键盘快捷键")
            .search_enabled(false)
            .content_width(440)
            .content_height(520)
            .build();
        d.add(&page);
        d.present(Some(&self.window))
    }
    pub(super) fn setup(self: &Rc<Self>, file: Option<PathBuf>) {
        let current = models::locate();
        let privacy = if self.state.borrow().store.is_some() {
            format!(
                "未导出的文字以明文保存在 {}。下次启动时省略 --recovery 即可关闭。",
                recovery::Store::directory().unwrap_or_default().display()
            )
        } else {
            "此窗口不读写草稿。若要在本机明文保存并恢复未导出的文字，请使用 --recovery 启动。"
                .into()
        };
        let d = if let Some(path) = current {
            let d = adw::AlertDialog::new(
                Some("模型与隐私"),
                Some(&format!(
                    "中文模型目录\n{}\n\n音频仅在本机处理。{privacy}",
                    path.display()
                )),
            );
            d.add_response("close", "关闭");
            d
        } else {
            let dir = models::user_dir().unwrap_or_default();
            let d = adw::AlertDialog::new(
                Some("安装中文语音模型？"),
                Some(&format!(
                    "从 Hugging Face 下载约 37.4 MiB，校验后即可离线使用。也可以把解压后的 zh.tzf 和 silero_vad.onnx 放到下方目录。\n\n{}\n\n{privacy}",
                    dir.display()
                )),
            );
            d.add_response("later", "稍后");
            d.set_close_response("later");
            d.add_response("check", "重新检测");
            d.add_response("download", "下载并安装");
            d.set_response_appearance("download", adw::ResponseAppearance::Suggested);
            d.connect_response(
                None,
                glib::clone!(
                    #[weak(rename_to=ui)]
                    self,
                    move |_, id| {
                        if id == "check" {
                            if models::locate().is_some() {
                                ui.installed(file.clone())
                            } else {
                                ui.toast("未找到完整模型，请检查两个文件")
                            }
                        } else if id == "download" {
                            ui.download(file.clone())
                        }
                    }
                ),
            );
            d
        };
        d.present(Some(&self.window))
    }
    fn installed(self: &Rc<Self>, file: Option<PathBuf>) {
        if file.is_some() {
            self.request(file)
        } else {
            self.toast("模型已就绪，可以开始听写")
        }
    }
    fn download(self: &Rc<Self>, file: Option<PathBuf>) {
        if self.installing.replace(true) {
            return;
        }
        let progress =
            adw::AlertDialog::new(Some("正在安装模型"), Some("正在下载并校验中文语音模型…"));
        progress.set_can_close(false);
        let spinner = gtk::Spinner::builder()
            .spinning(true)
            .height_request(32)
            .build();
        progress.set_extra_child(Some(&spinner));
        progress.present(Some(&self.window));
        let ui = self.clone();
        glib::spawn_future_local(async move {
            let result = gio::spawn_blocking(models::install_default)
                .await
                .unwrap_or_else(|_| Err("模型安装中断".into()));
            progress.force_close();
            ui.installing.set(false);
            match result {
                Ok(()) => ui.installed(file),
                Err(e) => ui.error("无法安装模型", &e),
            }
        });
    }
}
