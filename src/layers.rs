use super::*;
use egui::{pos2, vec2, Button, Context, Rect, Sense, Stroke, StrokeKind, Ui};
struct LayerDrag(usize);

fn toggle_icon(ui: &mut Ui, lock: bool, on: bool) -> bool {
    let (r, response) = ui.allocate_exact_size(vec2(23., 28.), Sense::click());
    let p = ui.painter();
    let c = r.center();
    let color = if on { ACCENT } else { Color32::from_gray(154) };
    if response.hovered() {
        p.rect_filled(r, 3., ui.visuals().widgets.hovered.weak_bg_fill);
    }
    let pen = Stroke::new(1.4_f32, color);
    if lock {
        let body = Rect::from_center_size(c + vec2(0., 3.), vec2(11., 8.));
        p.rect_stroke(body, 1., pen, StrokeKind::Middle);
        let dx = if on { 0. } else { 3. };
        p.add(egui::Shape::line(
            vec![
                c + vec2(-3. + dx, -1.),
                c + vec2(-3. + dx, -5.),
                c + vec2(-1. + dx, -7.),
                c + vec2(2. + dx, -7.),
                c + vec2(4. + dx, -5.),
                c + vec2(4. + dx, -2.),
            ],
            pen,
        ));
    } else {
        p.add(egui::Shape::closed_line(
            vec![
                c + vec2(-8., 0.),
                c + vec2(-4., -4.),
                c + vec2(0., -5.),
                c + vec2(4., -4.),
                c + vec2(8., 0.),
                c + vec2(4., 4.),
                c + vec2(0., 5.),
                c + vec2(-4., 4.),
            ],
            pen,
        ));
        p.circle_filled(c, 2., color);
        if !on {
            p.line_segment([c + vec2(-7., 7.), c + vec2(7., -7.)], pen);
        }
    }
    response
        .on_hover_text(match (lock, on) {
            (true, true) => "Разблокировать слой",
            (true, false) => "Заблокировать слой",
            (false, true) => "Скрыть слой",
            (false, false) => "Показать слой",
        })
        .clicked()
}

impl Studio {
    fn add_layer(&mut self, duplicate: bool) {
        if !self.project.fits(
            self.project.doc().frames.len(),
            self.project.doc().layers.len() + 1,
        ) {
            self.status = "Достигнут лимит слоёв или пикселей".into();
            return;
        }
        self.record();
        let at = self.layer + 1;
        let blank = Rc::new(vec![[0; 4]; self.project.doc().w * self.project.doc().h]);
        for frame in &mut self.project.doc_mut().frames {
            frame.cels.insert(
                at,
                if duplicate {
                    frame.cels[self.layer].clone()
                } else {
                    blank.clone()
                },
            );
        }
        let mut layer = Layer::new(at + 1);
        if duplicate {
            layer = self.project.doc().layers[self.layer].clone();
            layer.locked = false;
            layer.name = format!(
                "{} (копия)",
                self.project.doc().layers[self.layer]
                    .name
                    .chars()
                    .take(54)
                    .collect::<String>()
            );
        }
        self.project.doc_mut().layers.insert(at, layer);
        self.layer = at;
        self.layer_name = None;
    }
    fn shift_layer(&mut self, to: usize) {
        self.record();
        let layer = self.project.doc_mut().layers.remove(self.layer);
        self.project.doc_mut().layers.insert(to, layer);
        for frame in &mut self.project.doc_mut().frames {
            let cel = frame.cels.remove(self.layer);
            frame.cels.insert(to, cel);
        }
        self.layer = to;
        self.layer_name = None;
    }
    fn layer_thumbnail(&mut self, ctx: &Context, i: usize) -> egui::TextureId {
        let cel = &self.project.doc().frames[self.selected].cels[i];
        if let Some((_, t)) = self
            .thumbnail_cache
            .iter()
            .find(|(w, _)| w.as_ptr() == Rc::as_ptr(cel))
        {
            return t.id();
        }
        let image = egui::ColorImage::from_rgba_unmultiplied(
            [self.project.doc().w, self.project.doc().h],
            cel.as_flattened(),
        );
        let tex = ctx.load_texture("layer", image, egui::TextureOptions::NEAREST);
        let id = tex.id();
        self.thumbnail_cache.push((Rc::downgrade(cel), tex));
        id
    }
    pub fn layers_panel(&mut self, ctx: &Context) {
        egui::SidePanel::right("layers")
            .exact_width(220.)
            .resizable(false)
            .show(ctx, |ui| {
                ui.add_space(6.);
                ui.horizontal(|ui| {
                    ui.strong("Слои");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if panels::primary(ui, "+ Слой").clicked() {
                            self.add_layer(false);
                        }
                    });
                });
                ui.separator();
                egui::ScrollArea::vertical()
                    .max_height((ui.available_height() - 140.).max(48.))
                    .show(ui, |ui| {
                        let mut drop = None;
                        for i in (0..self.project.doc().layers.len()).rev() {
                            ui.push_id(i, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 2.;
                                    let width = (ui.available_width() - 50.).max(60.);
                                    let (row, r) = ui.allocate_exact_size(
                                        vec2(width, 36.),
                                        Sense::click_and_drag(),
                                    );
                                    let v = ui.style().interact_selectable(&r, self.layer == i);
                                    ui.painter().rect_filled(row, 3., v.weak_bg_fill);
                                    if self.layer == i {
                                        ui.painter().rect_filled(
                                            Rect::from_min_size(row.min, vec2(2., row.height())),
                                            0.,
                                            ACCENT,
                                        );
                                    }
                                    for x in [6., 9.] {
                                        for y in [-4., 0., 4.] {
                                            ui.painter().circle_filled(
                                                row.left_center() + vec2(x, y),
                                                1.,
                                                Color32::from_gray(154),
                                            );
                                        }
                                    }
                                    let thumb = Rect::from_center_size(
                                        row.left_center() + vec2(29., 0.),
                                        vec2(
                                            self.project.doc().w as f32,
                                            self.project.doc().h as f32,
                                        ) * (28.
                                            / self.project.doc().w.max(self.project.doc().h)
                                                as f32),
                                    );
                                    let texture = self.layer_thumbnail(ctx, i);
                                    ui.painter().image(
                                        self.checker.id(),
                                        thumb,
                                        Rect::from_min_size(pos2(0., 0.), thumb.size() / 8.),
                                        Color32::WHITE,
                                    );
                                    ui.painter().image(
                                        texture,
                                        thumb,
                                        Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)),
                                        Color32::WHITE,
                                    );
                                    ui.painter()
                                        .with_clip_rect(row.intersect(ui.clip_rect()))
                                        .text(
                                            row.left_center() + vec2(50., 0.),
                                            egui::Align2::LEFT_CENTER,
                                            &self.project.doc().layers[i].name,
                                            egui::FontId::proportional(13.),
                                            v.fg_stroke.color,
                                        );
                                    let r = r
                                        .on_hover_text(format!(
                                            "{} · перетащите для изменения порядка",
                                            self.project.doc().layers[i].name
                                        ))
                                        .on_hover_cursor(egui::CursorIcon::Grab);
                                    if r.clicked() || r.drag_started() {
                                        self.cancel_gesture();
                                        self.layer = i;
                                        self.layer_name = None;
                                    }
                                    if r.double_clicked() {
                                        self.layer_name =
                                            Some(self.project.doc().layers[i].name.clone());
                                    }
                                    r.dnd_set_drag_payload(LayerDrag(i));
                                    if let Some(source) = r.dnd_hover_payload::<LayerDrag>() {
                                        if source.0 != i {
                                            let y = if i > source.0 {
                                                row.top()
                                            } else {
                                                row.bottom()
                                            };
                                            ui.painter().hline(
                                                row.x_range(),
                                                y,
                                                Stroke::new(2.0_f32, ACCENT),
                                            );
                                        }
                                    }
                                    if let Some(source) = r.dnd_release_payload::<LayerDrag>() {
                                        if source.0 != i {
                                            drop = Some((source.0, i));
                                        }
                                    }
                                    if toggle_icon(ui, false, self.project.doc().layers[i].visible)
                                    {
                                        self.record();
                                        self.project.doc_mut().layers[i].visible =
                                            !self.project.doc().layers[i].visible;
                                    }
                                    if toggle_icon(ui, true, self.project.doc().layers[i].locked) {
                                        self.record();
                                        self.project.doc_mut().layers[i].locked =
                                            !self.project.doc().layers[i].locked;
                                    }
                                })
                            });
                        }
                        if let Some((from, to)) = drop {
                            self.layer = from;
                            self.shift_layer(to);
                        }
                    });
                ui.separator();
                ui.label("Непрозрачность слоя");
                let mut opacity = self.project.doc().layers[self.layer].opacity;
                let response = ui.add_enabled(
                    !self.project.doc().layers[self.layer].locked,
                    egui::Slider::new(&mut opacity, 0..=100).suffix(" %"),
                );
                if response.changed() {
                    if !self.opacity_edit {
                        self.record();
                    }
                    self.opacity_edit = ui.input(|i| i.pointer.primary_down());
                    self.project.doc_mut().layers[self.layer].opacity = opacity;
                }
                if !ui.input(|i| i.pointer.primary_down()) {
                    self.opacity_edit = false;
                }
                ui.menu_button("Слой", |ui| {
                    if ui
                        .add_enabled(
                            self.layer + 1 < self.project.doc().layers.len(),
                            Button::new("Выше"),
                        )
                        .on_hover_text("Поднять слой")
                        .clicked()
                    {
                        self.shift_layer(self.layer + 1);
                        ui.close_menu();
                    }
                    if ui
                        .add_enabled(self.layer > 0, Button::new("Ниже"))
                        .on_hover_text("Опустить слой")
                        .clicked()
                    {
                        self.shift_layer(self.layer - 1);
                        ui.close_menu();
                    }
                    if ui.button("Переименовать").clicked() {
                        self.layer_name = Some(self.project.doc().layers[self.layer].name.clone());
                        ui.close_menu();
                    }
                    if ui.button("Дублировать").clicked() {
                        self.add_layer(true);
                        ui.close_menu();
                    }
                    ui.separator();
                    let remove = ui.add_enabled(
                        !self.project.doc().layers[self.layer].locked,
                        Button::new("Удалить слой"),
                    );
                    if remove
                        .on_disabled_hover_text("Снимите блокировку слоя")
                        .on_hover_text("Удалить слой во всех кадрах (отмена: Ctrl+Z)")
                        .clicked()
                    {
                        self.cancel_gesture();
                        self.record();
                        self.layer_name = None;
                        if self.project.doc().layers.len() == 1 {
                            self.project.doc_mut().layers[0] = Layer::new(1);
                            let empty =
                                Rc::new(vec![[0; 4]; self.project.doc().w * self.project.doc().h]);
                            for frame in &mut self.project.doc_mut().frames {
                                frame.cels[0] = empty.clone();
                            }
                        } else {
                            self.project.doc_mut().layers.remove(self.layer);
                            for frame in &mut self.project.doc_mut().frames {
                                frame.cels.remove(self.layer);
                            }
                            self.layer = self.layer.min(self.project.doc().layers.len() - 1);
                        }
                        ui.close_menu();
                        self.status = "Слой удалён · Ctrl+Z для отмены".into();
                    }
                });
                if let Some(name) = &mut self.layer_name {
                    let response = ui.add(
                        egui::TextEdit::singleline(name)
                            .char_limit(64)
                            .desired_width(ui.available_width()),
                    );
                    let enter = response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                    if (ui.small_button("Применить").clicked() || enter) && !name.trim().is_empty()
                    {
                        let name = name.trim().to_owned();
                        self.record();
                        self.project.doc_mut().layers[self.layer].name = name;
                        self.layer_name = None;
                    }
                }
            });
    }
}
