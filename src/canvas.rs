use super::*;
use egui::{pos2, vec2, PointerButton, Rect, Sense, Stroke, StrokeKind};

impl Studio {
    pub fn canvas(&mut self, ctx: &Context) -> f32 {
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(Color32::from_rgb(23, 25, 29)))
            .show(ctx, |ui| {
                egui::Frame::NONE
                    .fill(PANEL)
                    .inner_margin(8)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.strong(self.name());
                            if self.version != self.saved {
                                ui.colored_label(ACCENT, "•")
                                    .on_hover_text("Есть несохранённые изменения");
                            }
                            ui.separator();
                            ui.weak(format!(
                                "{} × {} px",
                                self.project.doc().w,
                                self.project.doc().h
                            ));
                        });
                    });
                let (response, painter) =
                    ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
                let area = response.rect;
                let (w, h) = (self.project.doc().w as f32, self.project.doc().h as f32);
                let base = ((area.width() - 48.) / w)
                    .min((area.height() - 48.) / h)
                    .max(0.01);
                if response.dragged_by(PointerButton::Middle) {
                    self.pan += response.drag_delta();
                }
                let pointer = ctx.pointer_interact_pos();
                if response.hovered() {
                    let scroll = ctx.input(|i| i.smooth_scroll_delta.y);
                    if scroll != 0. {
                        let next = (self.zoom * (scroll * 0.008).exp()).clamp(0.25, 16.);
                        if let Some(p) = pointer {
                            let offset = p - area.center();
                            self.pan = offset - (offset - self.pan) * (next / self.zoom);
                        }
                        self.zoom = next;
                    }
                }
                let unit = base * self.zoom / if self.paint.tile { 3.0 } else { 1.0 };
                let rect = Rect::from_center_size(area.center() + self.pan, vec2(w, h) * unit);
                let copies = if self.paint.tile { 1 } else { 0 };
                let spread = vec2(w, h) * unit * copies as f32;
                let surface = Rect::from_min_max(rect.min - spread, rect.max + spread);
                let position = |p: egui::Pos2| {
                    let local = (p - rect.min) / unit;
                    (
                        (local.x.floor() as i32).clamp(
                            -copies * self.project.doc().w as i32,
                            (copies + 1) * self.project.doc().w as i32 - 1,
                        ),
                        (local.y.floor() as i32).clamp(
                            -copies * self.project.doc().h as i32,
                            (copies + 1) * self.project.doc().h as i32 - 1,
                        ),
                    )
                };
                let clamped = pointer.map(position);
                let hit = pointer
                    .filter(|p| surface.contains(*p) && area.contains(*p))
                    .map(position);
                self.cursor = if response.hovered() {
                    hit.map(|(x, y)| (x.rem_euclid(w as i32), y.rem_euclid(h as i32)))
                } else {
                    None
                };
                let pressed = ctx.input(|i| i.pointer.button_pressed(PointerButton::Primary));
                let down = ctx.input(|i| i.pointer.primary_down());
                if pressed && response.hovered() {
                    if let Some(p) = hit {
                        self.start_edit(p);
                    }
                }
                self.update_edit(ctx, hit, clamped, down, ctx.input(|i| i.modifiers.shift));
                let paint = painter.with_clip_rect(area.intersect(surface));
                let uv = Rect::from_min_max(pos2(0., 0.), pos2(1., 1.));
                painter.rect_filled(surface.expand(3.), 0., Color32::from_gray(13));
                paint.image(
                    self.checker.id(),
                    surface,
                    Rect::from_min_size(
                        pos2(0., 0.),
                        surface.size() / (unit * (24. / unit).ceil().max(2.)),
                    ),
                    Color32::WHITE,
                );
                let current = self.texture(ctx, self.selected);
                let mut ghosts = Vec::new();
                if self.onion && !self.playing {
                    for distance in (1..=self.onion_before.max(self.onion_after)).rev() {
                        let alpha =
                            (u16::from(self.onion_opacity) * 255 / 100 / distance as u16) as u8;
                        if distance <= self.onion_before && self.selected >= distance {
                            ghosts.push((
                                self.texture(ctx, self.selected - distance),
                                Color32::from_rgba_unmultiplied(175, 212, 255, alpha),
                            ));
                        }
                        if distance <= self.onion_after
                            && self.selected + distance < self.project.doc().frames.len()
                        {
                            ghosts.push((
                                self.texture(ctx, self.selected + distance),
                                Color32::from_rgba_unmultiplied(255, 207, 161, alpha),
                            ));
                        }
                    }
                }
                for row in -copies..=copies {
                    for col in -copies..=copies {
                        let tile_rect = rect.translate(vec2(col as f32 * w, row as f32 * h) * unit);
                        for &(id, tint) in &ghosts {
                            paint.image(id, tile_rect, uv, tint);
                        }
                        paint.image(current, tile_rect, uv, Color32::WHITE);
                    }
                }
                if self.grid && unit >= 2. {
                    let step = if unit >= 12. { 1 } else { 8 };
                    for x in (step..self.project.doc().w).step_by(step) {
                        let pos = rect.left() + x as f32 * unit;
                        paint.vline(
                            pos,
                            rect.y_range(),
                            Stroke::new(
                                1.0_f32,
                                Color32::from_black_alpha(if x % 8 == 0 { 94 } else { 40 }),
                            ),
                        );
                    }
                    for y in (step..self.project.doc().h).step_by(step) {
                        let pos = rect.top() + y as f32 * unit;
                        paint.hline(
                            rect.x_range(),
                            pos,
                            Stroke::new(
                                1.0_f32,
                                Color32::from_black_alpha(if y % 8 == 0 { 94 } else { 40 }),
                            ),
                        );
                    }
                }
                painter.rect_stroke(
                    rect,
                    0.,
                    Stroke::new(1.0_f32, Color32::from_rgb(139, 148, 160)),
                    StrokeKind::Outside,
                );
                if self.paint.mirror_x {
                    paint.vline(
                        rect.center().x,
                        rect.y_range(),
                        Stroke::new(1.0_f32, ACCENT.gamma_multiply(0.65)),
                    );
                }
                if self.paint.mirror_y {
                    paint.hline(
                        rect.x_range(),
                        rect.center().y,
                        Stroke::new(1.0_f32, ACCENT.gamma_multiply(0.65)),
                    );
                }
                if let Some(s) = &self.selection {
                    for row in -copies..=copies {
                        for col in -copies..=copies {
                            let origin = rect.min
                                + vec2(
                                    s.area.x as f32 + col as f32 * w,
                                    s.area.y as f32 + row as f32 * h,
                                ) * unit;
                            for &(a, b) in s.edges.iter() {
                                let pts = [
                                    origin + vec2(a.0 as f32, a.1 as f32) * unit,
                                    origin + vec2(b.0 as f32, b.1 as f32) * unit,
                                ];
                                paint.line_segment(pts, Stroke::new(1.5_f32, ACCENT));
                            }
                        }
                    }
                }
                if let Some((x, y)) = hit.filter(|_| response.hovered()) {
                    let size = if self.tool.has_size() {
                        self.brush_size()
                    } else {
                        1
                    };
                    response.on_hover_cursor(egui::CursorIcon::Crosshair);
                    let cell = Rect::from_min_size(
                        rect.min + vec2((x - size / 2) as f32, (y - size / 2) as f32) * unit,
                        Vec2::splat(unit * size as f32),
                    );
                    paint.rect_stroke(
                        cell,
                        0.,
                        Stroke::new(1.0_f32, Color32::WHITE),
                        StrokeKind::Inside,
                    );
                }
                unit * ctx.pixels_per_point()
            })
            .inner
    }
}
