use super::*;
const BLUE: Color32 = Color32::from_rgb(28, 113, 216);
const RED: Color32 = Color32::from_rgb(192, 28, 40);
fn icon(p: &Painter, c: Pos2, s: f32, color: Color32, file: bool) {
    let pt = |x, y| c + vec2(x, y) * s;
    let line = Stroke::new(1.8 * s, color);
    if file {
        p.add(Shape::line(
            vec![
                pt(-8., 7.),
                pt(-8., -7.),
                pt(-2., -7.),
                pt(0., -4.),
                pt(8., -4.),
                pt(8., 7.),
                pt(-8., 7.),
            ],
            line,
        ));
        p.line_segment([pt(-7., -1.), pt(7., -1.)], line);
    } else {
        p.rect_filled(
            Rect::from_center_size(pt(0., -3.), vec2(7., 12.) * s),
            4. * s,
            color,
        );
        let mut arc = vec![pt(-6.5, -2.)];
        for i in 0..=20 {
            let a = i as f32 * std::f32::consts::PI / 20.;
            arc.push(pt(-6.5 * a.cos(), 6. * a.sin()))
        }
        arc.push(pt(6.5, -2.));
        p.add(Shape::line(arc, line));
        p.line_segment([pt(0., 6.), pt(0., 10.)], line);
    }
}
fn resize(ctx: &Context) {
    use ResizeDirection::*;
    if ctx.input(|i| i.viewport().maximized.unwrap_or(false)) {
        return;
    }
    let Some(pos) = ctx.pointer_hover_pos() else {
        return;
    };
    let r = ctx.screen_rect().shrink(5.);
    let d = match (
        pos.x < r.left(),
        pos.x > r.right(),
        pos.y < r.top(),
        pos.y > r.bottom(),
    ) {
        (true, _, true, _) => NorthWest,
        (true, _, _, true) => SouthWest,
        (_, true, true, _) => NorthEast,
        (_, true, _, true) => SouthEast,
        (true, ..) => West,
        (_, true, ..) => East,
        (_, _, true, _) => North,
        (_, _, _, true) => South,
        _ => return,
    };
    ctx.set_cursor_icon(match d {
        West | East => CursorIcon::ResizeHorizontal,
        North | South => CursorIcon::ResizeVertical,
        NorthEast | SouthWest => CursorIcon::ResizeNeSw,
        _ => CursorIcon::ResizeNwSe,
    });
    if ctx.input(|i| i.pointer.primary_pressed()) {
        ctx.send_viewport_cmd(ViewportCommand::BeginResize(d))
    }
}

impl App {
    fn header(&mut self, ui: &mut Ui) {
        let r = ui.max_rect();
        let c = r.center();
        let dark = ui.visuals().dark_mode;
        let fg = ui.visuals().text_color();
        let p = ui.painter().clone();
        let drag = ui.interact(r.shrink(5.), "title".into(), Sense::click_and_drag());
        if drag.drag_started() {
            ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag)
        }
        if drag.double_clicked() {
            ui.ctx().send_viewport_cmd(ViewportCommand::Maximized(
                !ui.input(|i| i.viewport().maximized.unwrap_or(false)),
            ))
        }
        let gray = if dark {
            Color32::from_gray(66)
        } else {
            Color32::from_gray(228)
        };
        if r.width() > 560. {
            p.text(
                pos2(18., c.y),
                Align2::LEFT_CENTER,
                "TinyASR",
                FontId::proportional(17.),
                fg,
            );
        }
        for (i, name) in ["听写", "音频文件"].iter().enumerate() {
            let center = c + vec2(if i == 0 { -54. } else { 54. }, 0.);
            let b = Rect::from_center_size(center, vec2(106., 36.));
            let a = ui.interact(b, Id::new(("view", i)), Sense::click());
            if self.tab == i || a.hovered() && self.job.is_none() {
                p.rect_filled(
                    b,
                    9.,
                    if self.tab == i {
                        gray
                    } else {
                        gray.gamma_multiply(0.5)
                    },
                );
            }
            let x = if i == 0 { 15. } else { 27. };
            icon(&p, center - vec2(x + 10., 0.), 0.84, fg, i == 1);
            p.text(
                center + vec2(12., 0.),
                Align2::CENTER_CENTER,
                *name,
                FontId::proportional(15.),
                fg,
            );
            if a.clicked() && self.job.is_none() {
                self.tab = i;
                self.error.clear();
                self.toast = None;
            }
        }
        let close = pos2(r.right() - 24., c.y);
        let a = ui
            .interact(
                Rect::from_center_size(close, vec2(30., 30.)),
                Id::new("close"),
                Sense::click(),
            )
            .on_hover_text("关闭");
        p.circle_filled(close, 12., if a.hovered() { Color32::GRAY } else { gray });
        for y in [-4., 4.] {
            p.line_segment(
                [close - vec2(4., y), close + vec2(4., y)],
                Stroke::new(1.7_f32, fg),
            );
        }
        if a.clicked() {
            if self.needs_close_prompt() {
                self.closing = true;
            } else {
                ui.ctx().send_viewport_cmd(ViewportCommand::Close)
            }
        }
        let menu = Rect::from_center_size(close - vec2(55., 0.), vec2(66., 34.));
        ui.scope_builder(UiBuilder::new().max_rect(menu), |ui| {
            ui.add_enabled_ui(self.job.is_none(), |ui| {
                ui.spacing_mut().button_padding = vec2(9., 7.);
                ui.menu_button(
                    if self.traditional {
                        "繁體    "
                    } else {
                        "简体    "
                    },
                    |ui| {
                        for (value, s) in [(false, "简体中文"), (true, "繁體中文")] {
                            if ui
                                .selectable_value(&mut self.traditional, value, s)
                                .clicked()
                            {
                                ui.close_menu()
                            }
                        }
                    },
                );
            });
        });
        let m = menu.right_center() - vec2(14., 0.);
        p.add(Shape::line(
            vec![m + vec2(-4., -2.), m + vec2(0., 2.), m + vec2(4., -2.)],
            Stroke::new(1.5_f32, fg),
        ));
        p.hline(
            r.x_range(),
            r.bottom() - 1.,
            Stroke::new(
                1_f32,
                if dark {
                    Color32::BLACK
                } else {
                    Color32::from_gray(212)
                },
            ),
        );
    }
    fn idle(&mut self, ui: &mut Ui) {
        let file = self.tab == 1;
        let center = ui.max_rect().center();
        let p = ui.painter().clone();
        let c = center - vec2(0., 77.);
        let dark = ui.visuals().dark_mode;
        let accent = if dark {
            Color32::from_rgb(120, 174, 237)
        } else {
            BLUE
        };
        for i in -10i32..=10 {
            let x = i as f32 * 8.;
            let h = [4., 9., 17., 10., 23., 13., 7., 14., 8., 5., 2.][i.unsigned_abs() as usize];
            p.rect_filled(
                Rect::from_center_size(c + vec2(x, 0.), vec2(4., h * 2.)),
                2.,
                accent.gamma_multiply(0.46),
            );
        }
        p.circle_filled(c, 39., BLUE);
        icon(&p, c, 2.25, Color32::WHITE, file);
        p.text(
            center - vec2(0., 6.),
            Align2::CENTER_CENTER,
            if file {
                "转写音频文件"
            } else {
                "语音听写"
            },
            FontId::proportional(25.),
            ui.visuals().strong_text_color(),
        );
        p.text(
            center + vec2(0., 30.),
            Align2::CENTER_CENTER,
            if file {
                "拖入 WAV、MP3、M4A、FLAC 或 OGG 文件"
            } else {
                "开始说话后，文字会实时显示在这里"
            },
            FontId::proportional(15.),
            if dark {
                Color32::from_gray(188)
            } else {
                Color32::from_gray(90)
            },
        );
        if ui.max_rect().height() >= 285. {
            let status = if self.store.is_none() {
                "本窗口未启用异常恢复"
            } else if matches!(self.pages[self.tab].recovery, Recovery::Unreadable(_)) {
                "此页暂停自动保存"
            } else {
                "未导出的文字将以明文保存在本机"
            };
            let rect = p.text(
                center + vec2(0., 130.),
                Align2::CENTER_CENTER,
                status,
                FontId::proportional(13.),
                ui.visuals().text_color(),
            );
            if let Some(store) = &self.store {
                ui.interact(rect, Id::new("recovery-path"), Sense::hover())
                    .on_hover_text(format!(
                        "{} · 用 --no-recovery 启动可关闭",
                        store.path(self.tab).display()
                    ));
            }
        }
        let b = Rect::from_center_size(center + vec2(0., 87.), vec2(152., 44.));
        if ui
            .put(
                b,
                Button::new(
                    RichText::new(if file {
                        "选择音频文件"
                    } else {
                        "开始听写"
                    })
                    .color(Color32::WHITE)
                    .size(16.),
                )
                .fill(BLUE)
                .corner_radius(24),
            )
            .clicked()
        {
            if file {
                self.choose(false)
            } else {
                self.request(ui.ctx(), None)
            }
        }
    }
    fn content(&mut self, ui: &mut Ui) {
        let file = self.tab == 1;
        let mut title = self.pages[self.tab].source.clone();
        if !file {
            title = "听写文本".into()
        }
        ui.horizontal(|ui| {
            if let Some(j) = &self.job {
                if !j.ready {
                    ui.spinner();
                    ui.label("正在准备模型…");
                } else {
                    let t = j.frames / 16000;
                    if !file {
                        let (r, _) = ui.allocate_exact_size(vec2(25., 28.), Sense::hover());
                        for i in -2i32..=2 {
                            let h =
                                4. + (j.level.sqrt() * 33.).min(23.) * (1. - i.abs() as f32 * 0.27);
                            ui.painter().rect_filled(
                                Rect::from_center_size(
                                    r.center() + vec2(i as f32 * 5., 0.),
                                    vec2(3., h),
                                ),
                                2.,
                                RED,
                            );
                        }
                    }
                    ui.label(format!(
                        "{}   {:02}:{:02}",
                        if j.stop.load(Relaxed) {
                            "正在结束"
                        } else if file {
                            "已处理"
                        } else {
                            "正在听写"
                        },
                        t / 60,
                        t % 60
                    ));
                }
            } else {
                ui.add_sized(
                    [ui.available_width() - 100., 26.],
                    Label::new(RichText::new(title).strong())
                        .halign(Align::Min)
                        .truncate(),
                );
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(format!(
                    "{} 字",
                    self.pages[self.tab].chars + self.draft.chars().count()
                ));
            });
        });
        ui.add_space(6.);
        let bg = if ui.visuals().dark_mode {
            Color32::from_gray(48)
        } else {
            Color32::WHITE
        };
        let height = ui.available_height() - 98.;
        Frame::new()
            .fill(bg)
            .inner_margin(18)
            .corner_radius(12)
            .stroke(Stroke::new(1_f32, Color32::from_black_alpha(28)))
            .show(ui, |ui| {
                ui.set_min_size(vec2(ui.available_width(), height));
                ScrollArea::vertical()
                    .max_height(height)
                    .stick_to_bottom(self.job.is_some())
                    .show(ui, |ui| {
                        let page = &mut self.pages[self.tab];
                        if self.job.is_some() {
                            if page.text.is_empty() && self.draft.is_empty() {
                                ui.label(if file {
                                    "正在识别音频…"
                                } else {
                                    "等待语音…"
                                });
                            } else {
                                if page.preview().len() < page.text.len() {
                                    ui.label("正在显示最近的文字，停止后可查看全文");
                                }
                                let mut job = egui::text::LayoutJob::default();
                                for (s, color) in [
                                    (page.preview(), ui.visuals().text_color()),
                                    (
                                        self.draft.as_str(),
                                        if ui.visuals().dark_mode {
                                            Color32::LIGHT_BLUE
                                        } else {
                                            BLUE
                                        },
                                    ),
                                ] {
                                    job.append(
                                        s,
                                        0.,
                                        TextFormat {
                                            font_id: FontId::proportional(20.),
                                            color,
                                            line_height: Some(32.),
                                            ..Default::default()
                                        },
                                    );
                                }
                                ui.label(job);
                            }
                        } else {
                            if ui
                                .add(
                                    TextEdit::multiline(&mut page.text)
                                        .frame(false)
                                        .font(FontId::proportional(19.))
                                        .desired_width(f32::INFINITY)
                                        .desired_rows(1)
                                        .min_size(vec2(ui.available_width(), height)),
                                )
                                .changed()
                            {
                                page.edited = true;
                                page.dirty = true;
                                page.chars = page.text.chars().count();
                            }
                        }
                    });
            });
        ui.add_space(6.);
        ui.horizontal(|ui| {
            if let Some(j) = &self.job {
                if ui
                    .add_enabled(
                        !j.stop.load(Relaxed),
                        Button::new(
                            RichText::new(if file { "取消转写" } else { "停止听写" })
                                .color(Color32::WHITE),
                        )
                        .fill(RED)
                        .corner_radius(20)
                        .min_size(vec2(120., 38.)),
                    )
                    .clicked()
                {
                    j.stop.store(true, Relaxed)
                }
            } else if ui
                .add(
                    Button::new(if file { "导入音频" } else { "重新听写" })
                        .min_size(vec2(104., 38.)),
                )
                .clicked()
            {
                if file {
                    self.choose(false)
                } else {
                    self.request(ui.ctx(), None)
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let empty = self.pages[self.tab].text.is_empty() && self.draft.is_empty();
                if ui
                    .add_enabled(
                        !empty,
                        Button::new(RichText::new("复制全文").color(Color32::WHITE))
                            .fill(BLUE)
                            .min_size(vec2(100., 38.)),
                    )
                    .clicked()
                {
                    ui.ctx()
                        .copy_text(format!("{}{}", self.pages[self.tab].text, self.draft));
                    self.notify(ui.ctx(), "已复制全文")
                }
                if ui
                    .add_enabled(
                        !empty && self.job.is_none(),
                        Button::new("导出 TXT").min_size(vec2(100., 38.)),
                    )
                    .clicked()
                {
                    self.choose(true)
                }
            });
        });
    }
}
impl eframe::App for App {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        if self.approved {
            return;
        }
        self.poll(ctx);
        if ctx.input(|i| i.viewport().close_requested()) && self.needs_close_prompt() {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.closing = true;
        }

        if self.setup.is_none() && self.dialog.is_none() && self.pending.is_none() && !self.closing
        {
            resize(ctx);
            if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::R)) {
                if let Some(j) = &self.job {
                    if self.tab == 0 {
                        j.stop.store(true, Relaxed)
                    }
                } else {
                    self.request(ctx, None)
                }
            }

            if self.job.is_none() {
                if let Some(path) =
                    ctx.input(|i| i.raw.dropped_files.first().and_then(|d| d.path.clone()))
                {
                    self.request(ctx, Some(path))
                }
                if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::O)) {
                    self.choose(false)
                }
                if !self.pages[self.tab].text.is_empty()
                    && ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::S))
                {
                    self.choose(true)
                }
            }
        }
        let dark = ctx.style().visuals.dark_mode;
        TopBottomPanel::top("header")
            .exact_height(49.)
            .frame(Frame::new().fill(if dark {
                Color32::from_gray(48)
            } else {
                Color32::WHITE
            }))
            .show(ctx, |ui| self.header(ui));
        CentralPanel::default()
            .frame(Frame::new().inner_margin(20).fill(if dark {
                Color32::from_gray(36)
            } else {
                Color32::from_gray(246)
            }))
            .show(ctx, |ui| {
                if !self.recovery_error.is_empty() {
                    ui.colored_label(
                        if dark { Color32::LIGHT_RED } else { RED },
                        &self.recovery_error,
                    );
                }
                for i in 0..2 {
                    let color = if dark { Color32::LIGHT_RED } else { RED };
                    match &self.pages[i].recovery {
                        Recovery::Active => {}
                        Recovery::Unreadable(msg) => {
                            ui.colored_label(color, msg);
                        }
                        Recovery::WriteError(msg) => {
                            ui.colored_label(color, msg);
                            if ui.small_button("重试保存恢复副本").clicked() {
                                self.checkpoint(i, 0)
                            }
                        }
                        Recovery::Cleanup(msg) => {
                            ui.colored_label(color, msg);
                            if ui.small_button("重试清理").clicked() && self.cleanup(i) {
                                self.notify(ctx, "本地恢复副本已清除")
                            }
                        }
                    }
                }
                if !self.error.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        ui.colored_label(if dark { Color32::LIGHT_RED } else { RED }, &self.error);
                        if ui.small_button("关闭").clicked() {
                            self.error.clear()
                        }
                    });
                }
                if self.job.is_none() && self.pages[self.tab].text.is_empty() {
                    self.idle(ui)
                } else {
                    self.content(ui)
                }
            });
        if let Some((s, until)) = &self.toast {
            if Instant::now() < *until {
                Area::new("toast".into())
                    .anchor(Align2::CENTER_BOTTOM, [0., -78.])
                    .order(Order::Foreground)
                    .show(ctx, |ui| {
                        Frame::new()
                            .fill(Color32::from_gray(45))
                            .inner_margin(Margin::symmetric(22, 10))
                            .corner_radius(22)
                            .show(ui, |ui| {
                                ui.colored_label(Color32::WHITE, s);
                            });
                    });
            }
        }
        if std::mem::take(&mut self.pages[self.tab].edited) {
            self.checkpoint(self.tab, 0);
        }
        self.dialogs(ctx);
        if !self.closing {
            self.setup_dialog(ctx)
        }
    }
}
