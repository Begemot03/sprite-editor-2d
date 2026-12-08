use super::*;
use std::time::Duration;

impl Document {
    pub fn playback_range(&self) -> (usize, usize) {
        self.range.unwrap_or((0, self.frames.len() - 1))
    }
    pub fn duration(&self, i: usize) -> Duration {
        self.frames[i]
            .duration_ms
            .map(|ms| Duration::from_millis(u64::from(ms)))
            .unwrap_or_else(|| Duration::from_secs_f64(1. / f64::from(self.fps)))
    }
    pub fn range_duration(&self) -> Duration {
        let (a, b) = self.playback_range();
        (a..=b).map(|i| self.duration(i)).sum()
    }
    pub fn insert_frame(&mut self, i: usize, frame: Frame) {
        if let Some((a, b)) = self.range {
            self.range = Some((a + usize::from(i <= a), b + usize::from(i <= b + 1)));
        }
        self.frames.insert(i, frame);
    }
    pub fn delete_frame(&mut self, i: usize) {
        self.frames.remove(i);
        if let Some((a, b)) = self.range {
            let last = self.frames.len() - 1;
            let a = (a - usize::from(i < a)).min(last);
            let b = b.saturating_sub(usize::from(i <= b)).clamp(a, last);
            self.range = Some((a, b));
        }
    }

    /// Advance from the start of the displayed frame, keeping the fractional frame time.
    pub fn advance(&self, frame: &mut usize, tick: &mut Instant, now: Instant) -> Option<Duration> {
        let (first, last) = self.playback_range();
        if !(first..=last).contains(frame) {
            *frame = first;
            *tick = now;
        }
        let mut elapsed = now.saturating_duration_since(*tick);
        if elapsed >= self.duration(*frame) && self.looping {
            let cycle = self.range_duration();
            if elapsed >= cycle {
                elapsed = Duration::from_nanos((elapsed.as_nanos() % cycle.as_nanos()) as u64);
                *tick = now - elapsed;
            }
        }
        loop {
            let length = self.duration(*frame);
            if elapsed < length {
                return Some(length - elapsed);
            }
            if *frame == last && !self.looping {
                return None;
            }
            elapsed -= length;
            *tick += length;
            *frame = if *frame == last { first } else { *frame + 1 };
        }
    }
}

pub struct Preview {
    pub open: bool,
    frame: usize,
    tick: Instant,
    running: bool,
    scale: u8,
}
impl Default for Preview {
    fn default() -> Self {
        Self {
            open: false,
            frame: 0,
            tick: Instant::now(),
            running: true,
            scale: 1,
        }
    }
}
impl Preview {
    pub fn restart(&mut self, first: usize) {
        self.frame = first;
        self.tick = Instant::now();
        self.running = true;
    }
}
impl Studio {
    pub fn show_preview(&mut self, ctx: &Context) {
        if !self.preview.open {
            return;
        }
        let (first, last) = self.project.doc().playback_range();
        if !(first..=last).contains(&self.preview.frame) {
            self.preview.restart(first);
        }
        if self.preview.running && first != last {
            if let Some(wait) = self.project.doc().advance(
                &mut self.preview.frame,
                &mut self.preview.tick,
                Instant::now(),
            ) {
                ctx.request_repaint_after(wait);
            } else {
                self.preview.running = false;
            }
        }
        let frame = self.preview.frame;
        let texture = self.texture(ctx, frame);
        let checker = self.checker.id();
        let size = egui::vec2(self.project.doc().w as f32, self.project.doc().h as f32);
        let preview = &mut self.preview;
        let title = "Предпросмотр анимации";
        ctx.show_viewport_immediate(
            egui::ViewportId::from_hash_of("sprite-animation-preview"),
            egui::ViewportBuilder::default()
                .with_title(title)
                .with_inner_size([300., 240.])
                .with_min_inner_size([216., 140.])
                .with_always_on_top()
                .with_active(false),
            |ctx, class| {
                if class != egui::ViewportClass::Embedded
                    && ctx.input(|i| i.viewport().close_requested())
                {
                    preview.open = false;
                    ctx.request_repaint_of(egui::ViewportId::ROOT);
                    return;
                }
                let content = |ui: &mut egui::Ui| {
                    ui.horizontal(|ui| {
                        if ui
                            .button(if preview.running {
                                "Пауза"
                            } else {
                                "Пуск"
                            })
                            .clicked()
                        {
                            if preview.running {
                                preview.running = false;
                            } else {
                                if preview.frame == last {
                                    preview.frame = first;
                                }
                                preview.tick = Instant::now();
                                preview.running = true;
                            }
                            ctx.request_repaint_of(egui::ViewportId::ROOT);
                        }
                        egui::ComboBox::from_id_salt("preview-scale")
                            .width(58.)
                            .selected_text(format!("{}×", preview.scale))
                            .show_ui(ui, |ui| {
                                for scale in [1, 2, 4, 8] {
                                    ui.selectable_value(
                                        &mut preview.scale,
                                        scale,
                                        format!("{scale}×"),
                                    );
                                }
                            });
                        ui.monospace(format!("{} / {}", frame + 1, last + 1));
                    });
                    ui.separator();
                    let physical_scale = f32::from(preview.scale) / ctx.pixels_per_point();
                    egui::ScrollArea::both()
                        .auto_shrink([false, false])
                        .show_viewport(ui, |ui, view| {
                            let image_size = size * physical_scale;
                            let (_, outer) = ui.allocate_space(view.size().max(image_size));
                            let rect = egui::Rect::from_center_size(outer.center(), image_size);
                            ui.painter().image(
                                checker,
                                rect,
                                egui::Rect::from_min_size(egui::Pos2::ZERO, image_size / 16.),
                                Color32::WHITE,
                            );
                            ui.painter().image(
                                texture,
                                rect,
                                egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
                                Color32::WHITE,
                            );
                        });
                };
                if class == egui::ViewportClass::Embedded {
                    let mut open = true;
                    egui::Window::new(title)
                        .default_size([300., 240.])
                        .open(&mut open)
                        .show(ctx, content);
                    preview.open = open;
                } else {
                    egui::CentralPanel::default().show(ctx, content);
                }
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preview_skips_complete_cycles_and_holds_the_last_frame() {
        let mut doc = Document::blank(1, 1);
        doc.frames.resize(3, doc.frames[0].clone());
        doc.range = Some((1, 2));
        doc.frames[1].duration_ms = Some(30);
        doc.frames[2].duration_ms = Some(70);
        let start = Instant::now();
        let mut tick = start;
        let mut frame = 1;
        assert_eq!(
            doc.advance(&mut frame, &mut tick, start + Duration::from_millis(340)),
            Some(Duration::from_millis(60))
        );
        assert_eq!(frame, 2);
        doc.looping = false;
        assert_eq!(
            doc.advance(&mut frame, &mut tick, start + Duration::from_millis(400)),
            None
        );
        assert_eq!(frame, 2);
    }
}
