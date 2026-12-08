use super::*;
use crate::project::{Animation, MAX_ANIMATIONS};

#[derive(Clone, Copy, PartialEq)]
enum Action {
    New,
    Duplicate,
    Rename,
}
pub struct ClipDialog {
    action: Action,
    name: String,
    focus: bool,
}

impl Studio {
    fn remember_clip(&mut self) {
        let clip = &mut self.project.animations[self.project.active];
        clip.frame = self.selected;
        clip.layer = self.layer;
    }
    pub fn reset_clip_view(&mut self) {
        self.cancel_gesture();
        self.selection = None;
        self.layer_name = None;
        self.opacity_edit = false;
        self.playing = false;
        self.clip_dialog = None;
        self.cursor = None;
        self.textures.clear();
        self.thumbnail_cache.clear();
        let clip = &self.project.animations[self.project.active];
        self.selected = clip.frame.min(clip.drawing.frames.len() - 1);
        self.layer = clip.layer.min(clip.drawing.layers.len() - 1);
        self.preview.restart(clip.drawing.playback_range().0);
        self.reveal_clip = true;
    }
    pub fn switch_clip(&mut self, index: usize) {
        if self.project.active == index {
            return;
        }
        self.remember_clip();
        self.project.active = index;
        self.reset_clip_view();
    }
    fn open_clip_dialog(&mut self, action: Action) {
        let clip = &self.project.animations[self.project.active];
        let name = match action {
            Action::Rename => clip.name.clone(),
            Action::Duplicate | Action::New => {
                let base = if action == Action::New {
                    "Анимация".to_string()
                } else {
                    format!("{} — копия", clip.name.chars().take(36).collect::<String>())
                };
                (1..)
                    .map(|i| format!("{base} {i}"))
                    .find(|s| self.project.valid_name(s, None))
                    .unwrap()
            }
        };
        self.playing = false;
        self.clip_dialog = Some(ClipDialog {
            action,
            name,
            focus: true,
        });
    }
    fn apply_clip(&mut self, action: Action, name: String) {
        if action == Action::Rename {
            if self.project.animations[self.project.active].name != name {
                self.record();
                self.project.animations[self.project.active].name = name;
            }
            return;
        }
        let doc = self.project.doc();
        let pixels = if action == Action::Duplicate {
            doc.pixel_count()
        } else {
            doc.w * doc.h
        };
        if self.project.animations.len() >= MAX_ANIMATIONS
            || self.project.pixel_count() + pixels > MAX_PIXELS
        {
            self.status = "Достигнут лимит анимаций или пикселей проекта".into();
            return;
        }
        let mut clip = if action == Action::Duplicate {
            self.project.animations[self.project.active].clone()
        } else {
            Animation::new(name.clone(), Document::blank(doc.w, doc.h))
        };
        clip.name = name;
        clip.frame = 0;
        clip.layer = 0;
        self.record();
        self.remember_clip();
        let at = self.project.active + 1;
        self.project.animations.insert(at, clip);
        self.project.active = at;
        self.reset_clip_view();
    }
    pub fn clip_dialog_ui(&mut self, ctx: &Context) {
        let Some(mut dialog) = self.clip_dialog.take() else {
            return;
        };
        let (title, apply) = match dialog.action {
            Action::New => ("Новая анимация", "Создать"),
            Action::Duplicate => ("Копия анимации", "Создать копию"),
            Action::Rename => ("Переименовать анимацию", "Сохранить"),
        };
        let mut submit = false;
        let mut cancel = false;
        let modal = egui::Modal::new("name-animation".into()).show(ctx, |ui| {
            ui.heading(title);
            ui.label("Название");
            let mut field = egui::TextEdit::singleline(&mut dialog.name)
                .desired_width(240.)
                .char_limit(48)
                .show(ui);
            let response = field.response;
            if dialog.focus {
                response.request_focus();
                field
                    .state
                    .cursor
                    .set_char_range(Some(egui::text::CCursorRange::two(
                        egui::text::CCursor::new(0),
                        egui::text::CCursor::new(dialog.name.chars().count()),
                    )));
                field.state.store(ctx, response.id);
                dialog.focus = false;
            }
            let valid = self.project.valid_name(
                dialog.name.trim(),
                (dialog.action == Action::Rename).then_some(self.project.active),
            );
            if !valid {
                ui.weak("Введите уникальное непустое название.");
            }
            submit = valid && response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            ui.horizontal(|ui| {
                submit |= ui.add_enabled(valid, egui::Button::new(apply)).clicked();
                cancel = ui.button("Отмена").clicked();
            });
        });
        if submit {
            self.apply_clip(dialog.action, dialog.name.trim().to_owned());
        } else if !cancel && !modal.should_close() {
            self.clip_dialog = Some(dialog);
        }
    }
    pub fn clip_tabs(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if panels::primary(ui, "+ Анимация").clicked() {
                self.open_clip_dialog(Action::New);
            }
            ui.menu_button("Управление", |ui| {
                if ui.button("Переименовать").clicked() {
                    self.open_clip_dialog(Action::Rename);
                    ui.close_menu();
                }
                if ui.button("Дублировать анимацию").clicked() {
                    self.open_clip_dialog(Action::Duplicate);
                    ui.close_menu();
                }
                if ui
                    .add_enabled(
                        self.project.animations.len() > 1,
                        egui::Button::new("Удалить анимацию"),
                    )
                    .clicked()
                {
                    self.record();
                    self.project.animations.remove(self.project.active);
                    self.project.active =
                        self.project.active.min(self.project.animations.len() - 1);
                    self.reset_clip_view();
                    ui.close_menu();
                }
            });
            ui.separator();
            let mut target = None;
            egui::ScrollArea::horizontal()
                .id_salt("animation-tabs")
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        for (i, clip) in self.project.animations.iter().enumerate() {
                            let selected = i == self.project.active;
                            let r = ui
                                .selectable_label(selected, &clip.name)
                                .on_hover_text("Переключить анимацию · Alt+← / Alt+→");
                            if selected && self.reveal_clip {
                                r.scroll_to_me(None);
                            }
                            if r.clicked() {
                                target = Some(i);
                            }
                        }
                    });
                });
            self.reveal_clip = false;
            if let Some(index) = target {
                self.switch_clip(index);
            }
        });
    }
}
