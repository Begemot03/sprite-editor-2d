use super::*;
use egui::{vec2, Button, RichText, Ui};

fn menu_item(ui: &mut Ui, text: &str) -> bool {
    let hit = ui.button(text).clicked();
    if hit {
        ui.close_menu();
    }
    hit
}
pub(super) fn primary(ui: &mut Ui, text: &str) -> egui::Response {
    ui.scope(|ui| {
        let w = &mut ui.visuals_mut().widgets;
        w.inactive.weak_bg_fill = Color32::from_rgb(62, 90, 115);
        w.hovered.weak_bg_fill = Color32::from_rgb(73, 107, 138);
        w.active.weak_bg_fill = Color32::from_rgb(49, 75, 100);
        ui.add(Button::new(
            RichText::new(text).strong().color(Color32::WHITE),
        ))
    })
    .inner
}
fn section(ui: &mut Ui, text: &str) {
    ui.add_space(6.);
    ui.label(
        RichText::new(text)
            .size(15.)
            .strong()
            .color(Color32::from_gray(236)),
    );
    ui.add_space(2.);
}
impl Studio {
    pub fn bar(&mut self, ctx: &Context) {
        egui::TopBottomPanel::top("menu")
            .exact_height(36.)
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.strong("Sprite Studio");
                    ui.separator();
                    ui.menu_button("Файл", |ui| {
                        for (label, action) in [
                            ("Новый проект    Ctrl+N", Action::New),
                            ("Открыть проект    Ctrl+O", Action::Open),
                            ("Импорт PNG…", Action::Import),
                        ] {
                            if menu_item(ui, label) {
                                self.request(action, ctx);
                            }
                        }
                        if menu_item(ui, "Добавить PNG как кадр…") {
                            self.import_frame();
                        }
                        ui.separator();
                        if menu_item(ui, "Сохранить    Ctrl+S") {
                            self.save(false);
                        }
                        if menu_item(ui, "Сохранить как…") {
                            self.save(true);
                        }
                    });
                    ui.menu_button("Правка", |ui| {
                        if ui
                            .add_enabled(!self.undo.is_empty(), Button::new("Отменить    Ctrl+Z"))
                            .clicked()
                        {
                            self.history(false);
                            ui.close_menu();
                        }
                        if ui
                            .add_enabled(!self.redo.is_empty(), Button::new("Повторить    Ctrl+Y"))
                            .clicked()
                        {
                            self.history(true);
                            ui.close_menu();
                        }
                    });
                    ui.menu_button("Обводка", |ui| {
                        if menu_item(ui, "Силуэт спрайта") {
                            self.outline(true);
                        }
                        if menu_item(ui, "Активный слой") {
                            self.outline(false);
                        }
                    });
                    ui.menu_button("Холст", |ui| {
                        ui.horizontal(|ui| {
                            ui.label("Зеркало");
                            ui.checkbox(&mut self.paint.mirror_x, "X");
                            ui.checkbox(&mut self.paint.mirror_y, "Y");
                        });
                        ui.checkbox(&mut self.paint.tile, "Tile Mode · 3 × 3");
                        ui.checkbox(&mut self.grid, "Пиксельная сетка");
                        if ui
                            .checkbox(&mut self.light_checker, "Светлый фон прозрачности")
                            .changed()
                        {
                            self.checker.set(
                                checker_image(self.light_checker),
                                egui::TextureOptions::NEAREST_REPEAT,
                            );
                        }
                        ui.checkbox(&mut self.onion, "Onion Skin");
                        if self.onion {
                            ui.add(
                                egui::Slider::new(&mut self.onion_before, 0..=6).text("предыдущих"),
                            );
                            ui.add(
                                egui::Slider::new(&mut self.onion_after, 0..=6).text("следующих"),
                            );
                            ui.add(
                                egui::Slider::new(&mut self.onion_opacity, 0..=100)
                                    .suffix(" %")
                                    .text("непрозрачность"),
                            );
                        }
                        ui.add_space(4.);
                        ui.weak("Колесо — масштаб\nСредняя кнопка — сдвиг");
                    });
                    ui.menu_button("Экспорт", |ui| {
                        if menu_item(ui, "Текущий кадр в PNG…") {
                            self.export(false);
                        }
                        if menu_item(ui, "Спрайт-лист активной анимации в PNG…")
                        {
                            self.export(true);
                        }
                    });
                });
            });
    }
    pub fn status_bar(&mut self, ui: &mut Ui, scale: f32) {
        ui.horizontal_centered(|ui| {
            if ui.small_button("−").on_hover_text("Уменьшить").clicked() {
                self.zoom = (self.zoom / 1.25).max(0.25);
            }
            ui.monospace(format!("{:.0}%", scale * 100.));
            if ui.small_button("+").on_hover_text("Увеличить").clicked() {
                self.zoom = (self.zoom * 1.25).min(16.);
            }
            if ui.small_button("Вписать в окно").clicked() {
                self.fit();
            }
            ui.separator();
            ui.monospace(
                self.cursor
                    .map(|(x, y)| format!("X {x}  Y {y}"))
                    .unwrap_or_else(|| "X —  Y —".into()),
            );
            ui.separator();
            ui.add(egui::Label::new(egui::RichText::new(&self.status).small()).truncate())
                .on_hover_text(&self.status);
        });
    }
    pub fn inspector(&mut self, ctx: &Context) {
        egui::SidePanel::left("inspector")
            .exact_width(232.)
            .resizable(false)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    section(ui, "Инструменты");
                    let tools = [
                        (Tool::Pencil, "Карандаш", "Карандаш (B)"),
                        (Tool::Eraser, "Ластик", "Ластик (E)"),
                        (Tool::Fill, "Заливка", "Заливка связной области (G)"),
                        (Tool::Pick, "Пипетка", "Взять цвет с холста (I)"),
                        (Tool::Line, "Линия", "Прямая линия (L)"),
                        (
                            Tool::Rectangle,
                            "Прямоугольник",
                            "Прямоугольник (R), Shift для квадрата",
                        ),
                        (Tool::Ellipse, "Эллипс", "Эллипс (O), Shift для круга"),
                        (
                            Tool::Gradient,
                            "Градиент",
                            "Протяните от первого цвета ко второму",
                        ),
                        (Tool::Select, "Выделение", "Прямоугольное выделение (M)"),
                        (Tool::Wand, "Палочка", "Волшебная палочка (W)"),
                        (Tool::Move, "Сдвиг", "Перемещение слоя или выделения (V)"),
                        (
                            Tool::Replace,
                            "Замена цвета",
                            "Заменить цвет под курсором во всём активном слое",
                        ),
                        (Tool::Dither, "Дизеринг", "Кисть с двухцветным узором (D)"),
                        (
                            Tool::Shade,
                            "Оттенки",
                            "Светлее или темнее по активной палитре",
                        ),
                    ];
                    egui::Grid::new("toolbox")
                        .num_columns(5)
                        .min_col_width(38.)
                        .spacing(vec2(4., 4.))
                        .show(ui, |ui| {
                            for (i, (tool, label, tip)) in tools.into_iter().enumerate() {
                                if crate::tool_button::tool_button(
                                    ui,
                                    tool,
                                    self.tool == tool,
                                    label,
                                    tip,
                                )
                                .clicked()
                                {
                                    self.cancel_gesture();
                                    self.tool = tool;
                                }
                                if i % 5 == 4 {
                                    ui.end_row();
                                }
                            }
                        });
                    ui.add_space(4.);
                    ui.separator();
                    let active_title = tools
                        .iter()
                        .find(|(tool, _, _)| *tool == self.tool)
                        .map(|(_, label, _)| *label)
                        .unwrap_or("");
                    section(ui, &format!("Параметры · {active_title}"));
                    match self.tool {
                        Tool::Pick => {
                            ui.weak("Щёлкните по пикселю, чтобы взять его видимый цвет.");
                        }
                        Tool::Fill => {
                            ui.weak("Заливка смежных пикселей основным цветом.");
                        }
                        Tool::Replace => {
                            ui.weak("Щёлкните по цвету для замены на активном слое.");
                        }
                        _ => {}
                    }
                    if matches!(self.tool, Tool::Rectangle | Tool::Ellipse) {
                        ui.checkbox(&mut self.paint.filled, "С заливкой");
                        ui.weak("Shift — круг или квадрат");
                    }
                    if matches!(self.tool, Tool::Gradient | Tool::Dither) {
                        if self.tool == Tool::Gradient {
                            ui.add(
                                egui::Slider::new(&mut self.paint.steps, 2..=64).text("ступеней"),
                            );
                            ui.checkbox(&mut self.paint.gradient_dither, "Дизеринг переходов");
                        } else {
                            ui.add(
                                egui::Slider::new(&mut self.paint.density, 0..=16).text("из 16"),
                            );
                        }
                    }
                    if self.tool == Tool::Shade {
                        ui.horizontal(|ui| {
                            ui.selectable_value(&mut self.paint.darker, false, "Светлее");
                            ui.selectable_value(&mut self.paint.darker, true, "Темнее");
                        });
                    }
                    if self.tool.has_size()
                        && !(self.paint.filled
                            && matches!(self.tool, Tool::Ellipse | Tool::Rectangle))
                    {
                        let size = if self.tool == Tool::Eraser {
                            &mut self.eraser_size
                        } else {
                            &mut self.pencil_size
                        };
                        ui.horizontal(|ui| {
                            ui.label("Размер");
                            ui.spacing_mut().slider_width = 74.;
                            ui.add(egui::Slider::new(size, 1..=32).suffix(" px"));
                        });
                    }
                    if matches!(self.tool, Tool::Select | Tool::Wand | Tool::Move) {
                        ui.weak(match self.tool {
                            Tool::Wand => "Щёлкните по связной области одного цвета.",
                            Tool::Move => "Потяните, чтобы сдвинуть выделение или весь слой.",
                            _ => "Протяните рамку. Перетащите её содержимое для переноса.",
                        });
                        ui.horizontal_wrapped(|ui| {
                            if ui
                                .add_enabled(self.selection.is_some(), Button::new("Копировать"))
                                .clicked()
                            {
                                self.copy_area();
                            }
                            if ui
                                .add_enabled(self.clipboard.is_some(), Button::new("Вставить"))
                                .clicked()
                            {
                                self.paste_area();
                            }
                            if ui
                                .add_enabled(self.selection.is_some(), Button::new("Очистить"))
                                .clicked()
                            {
                                self.delete_area();
                            }
                            if ui
                                .add_enabled(self.selection.is_some(), Button::new("Снять"))
                                .clicked()
                            {
                                self.selection = None;
                            }
                        });
                    }
                    ui.separator();
                    section(ui, "Цвета");
                    self.palettes.panel(
                        ui,
                        &mut self.ink,
                        &mut self.paint.secondary,
                        &mut self.status,
                    );
                    ui.add_space(8.);
                    ui.separator();
                });
            });
    }
    pub fn dialogs(&mut self, ctx: &Context) {
        if let Some(action) = self.confirm {
            let modal = egui::Modal::new("unsaved".into()).show(ctx, |ui| {
                ui.heading("Сохранить изменения?");
                ui.label(self.name());
                ui.horizontal(|ui| {
                    if ui.button("Сохранить").clicked() && self.save(false) {
                        self.confirm = None;
                        self.perform(action, ctx);
                    }
                    if ui.button("Продолжить без сохранения").clicked() {
                        self.confirm = None;
                        self.perform(action, ctx);
                    }
                    if ui.button("Отмена").clicked() {
                        self.confirm = None;
                    }
                });
            });
            if modal.should_close() {
                self.confirm = None;
            }
        } else if let Some(mut size) = self.new_size {
            let modal = egui::Modal::new("new".into()).show(ctx, |ui| {
                ui.heading("Новый спрайт");
                ui.horizontal(|ui| {
                    ui.label("Ширина");
                    ui.add(
                        egui::DragValue::new(&mut size[0])
                            .range(1..=MAX_SIDE)
                            .suffix(" px"),
                    );
                    ui.label("Высота");
                    ui.add(
                        egui::DragValue::new(&mut size[1])
                            .range(1..=MAX_SIDE)
                            .suffix(" px"),
                    );
                });
                self.new_size = Some(size);
                ui.horizontal(|ui| {
                    if ui.button("Создать").clicked() {
                        self.replace(Document::blank(size[0], size[1]).into(), None, false);
                        self.new_size = None;
                    }
                    if ui.button("Отмена").clicked() {
                        self.new_size = None;
                    }
                });
            });
            if modal.should_close() {
                self.new_size = None;
            }
        }
    }
}
