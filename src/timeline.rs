use super::*;
use egui::{pos2, vec2, Button, Rect, Sense, Stroke, StrokeKind};
struct FrameDrag(usize);
impl Studio {
    fn move_frame(&mut self, from: usize, to: usize) {
        if from == to {
            return;
        }
        self.record();
        let frame = self.project.doc_mut().frames.remove(from);
        self.project.doc_mut().frames.insert(to, frame);
        self.selected = to;
    }
    pub fn timeline(&mut self, ctx: &Context) {
        egui::TopBottomPanel::bottom("timeline")
            .exact_height(if self.timeline_open { 119. } else { 32. })
            .show(ctx, |ui| {
                if self.timeline_open {
                    self.clip_tabs(ui);
                }
                let count = self.project.doc().frames.len();
                ui.horizontal(|ui| {
                    let label = if self.timeline_open {
                        "Анимация"
                    } else {
                        &self.project.animations[self.project.active].name
                    };
                    let toggle = ui
                        .button(format!("    {label}"))
                        .on_hover_text("Свернуть или развернуть таймлайн");
                    let c = toggle.rect.left_center() + vec2(10., 0.);
                    let points = if self.timeline_open {
                        vec![c + vec2(-3.5, -2.), c + vec2(3.5, -2.), c + vec2(0., 2.5)]
                    } else {
                        vec![c + vec2(-2., -3.5), c + vec2(-2., 3.5), c + vec2(2.5, 0.)]
                    };
                    ui.painter().add(egui::Shape::convex_polygon(
                        points,
                        Color32::LIGHT_GRAY,
                        Stroke::NONE,
                    ));
                    if toggle.clicked() {
                        self.timeline_open = !self.timeline_open;
                    }
                    if ui
                        .add_enabled(
                            count > 1,
                            Button::new(if self.playing {
                                "Пауза"
                            } else {
                                "▶ Пуск"
                            }),
                        )
                        .on_hover_text("Пробел")
                        .clicked()
                    {
                        self.toggle_play();
                    }
                    if !self.timeline_open {
                        ui.monospace(format!("Кадр {} / {}", self.selected + 1, count));
                        return;
                    }
                    let mut speed = self.project.doc().fps;
                    if ui
                        .add(
                            egui::DragValue::new(&mut speed)
                                .range(1..=60)
                                .suffix(" FPS"),
                        )
                        .changed()
                    {
                        self.record();
                        self.project.doc_mut().fps = speed;
                    }
                    ui.separator();
                    if panels::primary(ui, "+ Кадр").clicked() {
                        self.insert(self.project.doc().empty_frame());
                    }
                    if ui
                        .button("Дублировать")
                        .on_hover_text("Дублировать кадр (Ctrl+Shift+D)")
                        .clicked()
                    {
                        self.insert(self.project.doc().frames[self.selected].clone());
                    }
                    ui.menu_button("Кадр", |ui| {
                        self.playing = false;
                        ui.strong(format!("Кадр {}", self.selected + 1));
                        let custom = self.project.doc().frames[self.selected].duration_ms;
                        let mut ms = custom.unwrap_or_else(|| {
                            (self.project.doc().duration(self.selected).as_secs_f64() * 1000.)
                                .round() as u16
                        });
                        ui.horizontal(|ui| {
                            ui.label("Длительность");
                            if ui
                                .add(
                                    egui::DragValue::new(&mut ms)
                                        .range(1..=MAX_DURATION_MS)
                                        .suffix(" мс"),
                                )
                                .changed()
                            {
                                self.record();
                                self.project.doc_mut().frames[self.selected].duration_ms = Some(ms);
                            }
                        });
                        if ui
                            .add_enabled(
                                custom.is_some(),
                                Button::new("Вернуть длительность по FPS"),
                            )
                            .clicked()
                        {
                            self.record();
                            self.project.doc_mut().frames[self.selected].duration_ms = None;
                        }
                        ui.separator();
                        for (label, step) in [("Сдвинуть влево", -1), ("Сдвинуть вправо", 1)]
                        {
                            let to = self.selected as isize + step;
                            if ui
                                .add_enabled(
                                    (0..self.project.doc().frames.len() as isize).contains(&to),
                                    Button::new(label),
                                )
                                .clicked()
                            {
                                self.move_frame(self.selected, to as usize);
                                ui.close_menu();
                            }
                        }
                        if ui
                            .add_enabled(
                                self.project.doc().frames.len() > 1,
                                Button::new("Удалить кадр"),
                            )
                            .clicked()
                        {
                            self.record();
                            self.project.doc_mut().delete_frame(self.selected);
                            self.selected = self.selected.min(self.project.doc().frames.len() - 1);
                            ui.close_menu();
                        }
                    });
                    ui.menu_button("Диапазон", |ui| {
                        let mut looping = self.project.doc().looping;
                        if ui.checkbox(&mut looping, "Циклически").changed() {
                            self.record();
                            self.project.doc_mut().looping = looping;
                        }
                        let mut limited = self.project.doc().range.is_some();
                        if ui
                            .checkbox(&mut limited, "Только выбранный диапазон")
                            .changed()
                        {
                            self.record();
                            self.project.doc_mut().range =
                                limited.then_some((0, self.project.doc().frames.len() - 1));
                        }
                        if let Some((a, b)) = self.project.doc().range {
                            let (mut start, mut end) = (a + 1, b + 1);
                            ui.horizontal(|ui| {
                                ui.label("С");
                                ui.add(egui::DragValue::new(&mut start).range(1..=end));
                                ui.label("по");
                                ui.add(
                                    egui::DragValue::new(&mut end)
                                        .range(start..=self.project.doc().frames.len()),
                                );
                            });
                            if (start - 1, end - 1) != (a, b) {
                                self.record();
                                self.project.doc_mut().range = Some((start - 1, end - 1));
                            }
                        }
                    });
                    if ui
                        .selectable_label(self.preview.open, "Предпросмотр")
                        .on_hover_text("Открыть отдельное окно анимации")
                        .clicked()
                    {
                        self.preview.open = !self.preview.open;
                        if self.preview.open {
                            self.preview.restart(self.project.doc().playback_range().0);
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.monospace(format!(
                            "{}/{}  ·  {:.2} с",
                            self.selected + 1,
                            self.project.doc().frames.len(),
                            self.project.doc().range_duration().as_secs_f32()
                        ));
                    });
                });
                if !self.timeline_open {
                    return;
                }
                let (first, last) = self.project.doc().playback_range();
                let mut drop = None;
                egui::ScrollArea::horizontal().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        for i in 0..self.project.doc().frames.len() {
                            let (r, response) =
                                ui.allocate_exact_size(vec2(96., 40.), Sense::click_and_drag());
                            let active = i == self.selected;
                            if self.playing && active {
                                response.scroll_to_me(None);
                            }
                            if !ui.is_rect_visible(r) {
                                continue;
                            }
                            let duration = format!(
                                "{:.0} мс",
                                self.project.doc().duration(i).as_secs_f64() * 1000.
                            );
                            let v = ui.style().interact_selectable(&response, active);
                            ui.painter().rect_filled(r, 3., v.weak_bg_fill);
                            let thumb = Rect::from_center_size(
                                r.left_center() + vec2(20., 0.),
                                vec2(self.project.doc().w as f32, self.project.doc().h as f32)
                                    * (30. / self.project.doc().w.max(self.project.doc().h) as f32),
                            );
                            ui.painter().image(
                                self.checker.id(),
                                thumb,
                                Rect::from_min_size(pos2(0., 0.), thumb.size() / 8.),
                                Color32::WHITE,
                            );
                            ui.painter().image(
                                self.texture(ctx, i),
                                thumb,
                                Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)),
                                Color32::WHITE,
                            );
                            ui.painter().text(
                                r.min + vec2(39., 4.),
                                egui::Align2::LEFT_TOP,
                                format!("{:02}", i + 1),
                                egui::FontId::monospace(13.),
                                Color32::WHITE,
                            );
                            ui.painter().text(
                                r.min + vec2(39., 22.),
                                egui::Align2::LEFT_TOP,
                                &duration,
                                egui::FontId::proportional(11.),
                                Color32::from_gray(195),
                            );
                            if self.project.doc().range.is_some() && (first..=last).contains(&i) {
                                ui.painter().hline(
                                    r.x_range(),
                                    r.bottom() - 1.,
                                    Stroke::new(2.0_f32, ACCENT),
                                );
                            }
                            if active {
                                ui.painter().rect_stroke(
                                    r,
                                    3.,
                                    Stroke::new(1.0_f32, ACCENT),
                                    StrokeKind::Inside,
                                );
                            }
                            if response.clicked() || response.drag_started() {
                                self.playing = false;
                                self.selected = i;
                            }
                            response.dnd_set_drag_payload(FrameDrag(i));
                            if let Some(from) = response.dnd_hover_payload::<FrameDrag>() {
                                if from.0 != i {
                                    ui.painter().vline(
                                        if from.0 < i { r.right() } else { r.left() },
                                        r.y_range(),
                                        Stroke::new(2.0_f32, ACCENT),
                                    );
                                }
                            }
                            if let Some(source) = response.dnd_release_payload::<FrameDrag>() {
                                drop = Some((source.0, i));
                            }
                        }
                    });
                });
                if let Some((from, to)) = drop {
                    self.move_frame(from, to);
                }
            });
    }
}
