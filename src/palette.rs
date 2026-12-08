use super::*;
use egui::{vec2, Button, Sense, Stroke, StrokeKind, Ui};
use serde::{Deserialize, Serialize};

const DEFAULT: [u32; 24] = [
    0x181a1f, 0x373b44, 0x606673, 0x959ba5, 0xc5c9cf, 0xf1efe8, 0x553746, 0x935468, 0xcf7384,
    0xe89674, 0xeebc80, 0xf4db9b, 0x344e47, 0x4e7662, 0x75a383, 0x9ed2bc, 0x599d9e, 0x347785,
    0x354566, 0x516896, 0x839fc7, 0xaebbdc, 0x8674a4, 0xb69bc5,
];
#[derive(Serialize, Deserialize, Clone)]
struct Palette {
    name: String,
    colors: Vec<Pixel>,
}
pub struct Palettes {
    items: Vec<Palette>,
    active: usize,
    name: Option<String>,
    hex: String,
    displayed: Option<Pixel>,
    load_failed: bool,
    background: bool,
    recent: Vec<Pixel>,
}
fn library_path() -> files::Result<PathBuf> {
    let root = std::env::var_os("APPDATA")
        .or_else(|| std::env::var_os("XDG_CONFIG_HOME"))
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .ok_or("Не найден каталог настроек")?;
    Ok(root.join("SpriteStudio").join("palettes.json"))
}
fn read() -> files::Result<Vec<Palette>> {
    let path = library_path()?;
    match std::fs::metadata(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        Ok(m) if m.len() > 4 * 1024 * 1024 => return Err("Слишком большой файл палитр".into()),
        Err(e) => return Err(e.into()),
        _ => {}
    }
    let values: Vec<Palette> = serde_json::from_reader(std::fs::File::open(path)?)?;
    if values.len() > 128
        || values
            .iter()
            .any(|p| p.name.is_empty() || p.name.chars().count() > 64 || p.colors.len() > 256)
    {
        return Err("Некорректная библиотека палитр".into());
    }
    Ok(values)
}
fn hex(p: Pixel) -> String {
    if p[3] == 255 {
        format!("#{:02X}{:02X}{:02X}", p[0], p[1], p[2])
    } else {
        format!("#{:02X}{:02X}{:02X}{:02X}", p[0], p[1], p[2], p[3])
    }
}
fn parse(s: &str) -> Option<Pixel> {
    let s = s.trim().trim_start_matches('#');
    if !matches!(s.len(), 6 | 8) || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut p = [255; 4];
    for (i, v) in p.iter_mut().enumerate().take(s.len() / 2) {
        *v = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(p)
}
impl Palettes {
    pub fn colors(&self) -> &[Pixel] {
        &self.items[self.active].colors
    }
    pub fn load() -> (Self, String) {
        let (mut items, status, failed) = match read() {
            Ok(items) => (items, "Готово".into(), false),
            Err(e) => (vec![], format!("Ошибка чтения палитр: {e}"), true),
        };
        if items.is_empty() {
            items.push(Palette {
                name: "Основная".into(),
                colors: DEFAULT
                    .iter()
                    .map(|n| {
                        let [_, r, g, b] = n.to_be_bytes();
                        [r, g, b, 255]
                    })
                    .collect(),
            });
        }
        (
            Self {
                items,
                active: 0,
                name: None,
                hex: String::new(),
                displayed: None,
                load_failed: failed,
                background: false,
                recent: vec![],
            },
            status,
        )
    }
    fn change(&mut self, status: &mut String, edit: impl FnOnce(&mut Vec<Palette>)) {
        let result = (|| -> files::Result<()> {
            if self.load_failed {
                return Err("Исправьте файл palettes.json перед сохранением".into());
            }
            let path = library_path()?;
            std::fs::create_dir_all(path.parent().unwrap())?;
            let mut items = self.items.clone();
            edit(&mut items);
            files::atomic(&path, |file| {
                use std::io::Write;
                let mut out = std::io::BufWriter::new(file);
                serde_json::to_writer(&mut out, &items)?;
                out.flush()?;
                Ok(())
            })?;
            self.items = items;
            Ok(())
        })();
        *status = match result {
            Ok(()) => "Палитра сохранена".into(),
            Err(e) => format!("Ошибка записи палитры: {e}"),
        };
    }
    pub fn remember(&mut self, color: Pixel) {
        self.recent.retain(|p| *p != color);
        self.recent.insert(0, color);
        self.recent.truncate(8);
    }
    pub fn panel(&mut self, ui: &mut Ui, fg: &mut Pixel, bg: &mut Pixel, status: &mut String) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.;
            for (secondary, label, color) in
                [(false, "Основной", &mut *fg), (true, "Фон", &mut *bg)]
            {
                ui.vertical(|ui| {
                    ui.set_width(78.);
                    ui.spacing_mut().item_spacing.y = 2.;
                    if ui
                        .selectable_label(self.background == secondary, label)
                        .clicked()
                    {
                        self.background = secondary;
                    }
                    let r = ui
                        .scope(|ui| {
                            ui.spacing_mut().interact_size = vec2(76., 23.);
                            ui.color_edit_button_srgba_unmultiplied(color)
                        })
                        .inner;
                    if r.clicked() || r.changed() {
                        self.background = secondary;
                    }
                    if self.background == secondary {
                        ui.painter().rect_stroke(
                            r.rect,
                            2.,
                            Stroke::new(1.5_f32, ACCENT),
                            StrokeKind::Outside,
                        );
                    }
                });
            }
            let (r, swap) = ui.allocate_exact_size(vec2(28., 24.), Sense::click());
            let v = ui.style().interact(&swap);
            ui.painter().rect_filled(r, 3., v.weak_bg_fill);
            for side in [-1., 1.] {
                let center = r.center() + vec2(0., -3. * side);
                let end = center + vec2(7. * side, 0.);
                ui.painter()
                    .line_segment([center - vec2(7. * side, 0.), end], v.fg_stroke);
                ui.painter().add(egui::Shape::line(
                    vec![end + vec2(-3. * side, -3.), end, end + vec2(-3. * side, 3.)],
                    v.fg_stroke,
                ));
            }
            if swap.on_hover_text("Обменять цвета (X)").clicked() {
                std::mem::swap(fg, bg);
            }
        });
        let ink = if self.background { bg } else { fg };
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("palettes")
                .width(126.)
                .selected_text(&self.items[self.active].name)
                .show_ui(ui, |ui| {
                    for (i, item) in self.items.iter().enumerate() {
                        ui.selectable_value(&mut self.active, i, &item.name);
                    }
                });
            if ui
                .small_button("+")
                .on_hover_text("Создать палитру")
                .clicked()
            {
                self.name = Some(String::new());
            }
        });
        if let Some(name) = &mut self.name {
            let r = ui.add(
                egui::TextEdit::singleline(name)
                    .hint_text("Название палитры")
                    .char_limit(64),
            );
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if enter || ui.small_button("Создать палитру").clicked() {
                let name = name.trim().to_string();
                if name.is_empty()
                    || self
                        .items
                        .iter()
                        .any(|p| p.name.eq_ignore_ascii_case(&name))
                {
                    *status = "Введите уникальное название палитры".into();
                } else if self.items.len() >= 128 {
                    *status = "Достигнут лимит палитр".into();
                } else {
                    let i = self.items.len();
                    self.change(status, |items| {
                        items.push(Palette {
                            name,
                            colors: vec![],
                        })
                    });
                    if self.items.len() > i {
                        self.active = i;
                        self.name = None;
                    }
                }
            }
        }
        ui.horizontal(|ui| {
            ui.label("HEX");
            if self.displayed != Some(*ink) {
                self.hex = hex(*ink);
                self.displayed = Some(*ink);
            }
            let r = ui
                .add(
                    egui::TextEdit::singleline(&mut self.hex)
                        .desired_width(89.)
                        .char_limit(9),
                )
                .on_hover_text("#RRGGBB или #RRGGBBAA");
            if r.changed() {
                if let Some(color) = parse(&self.hex) {
                    *ink = color;
                    self.displayed = Some(color);
                }
            }
            let i = self.active;
            let enabled = parse(&self.hex).is_some()
                && !self.items[i].colors.contains(ink)
                && self.items[i].colors.len() < 256;
            if ui
                .add_enabled(enabled, Button::new("+"))
                .on_hover_text("Добавить текущий цвет в палитру")
                .clicked()
            {
                self.change(status, |items| items[i].colors.push(*ink));
            }
        });
        let mut remove = None;
        let mut picked = None;
        egui::ScrollArea::vertical()
            .id_salt("swatch-scroll")
            .max_height(124.)
            .show(ui, |ui| {
                for (row, colors) in self.items[self.active].colors.chunks(8).enumerate() {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.;
                        for (col, &pixel) in colors.iter().enumerate() {
                            let (rect, r) = ui.allocate_exact_size(vec2(22., 22.), Sense::click());
                            let [r8, g, b, a] = pixel;
                            ui.painter().rect_filled(
                                rect,
                                2.,
                                Color32::from_rgba_unmultiplied(r8, g, b, a),
                            );
                            if *ink == pixel || r.hovered() {
                                ui.painter().rect_stroke(
                                    rect,
                                    2.,
                                    Stroke::new(1.5_f32, Color32::WHITE),
                                    StrokeKind::Inside,
                                );
                            }
                            let r = r.on_hover_text(hex(pixel));
                            if r.clicked() {
                                picked = Some(pixel);
                                *ink = pixel;
                                self.hex = hex(pixel);
                                self.displayed = Some(pixel);
                            }
                            r.context_menu(|ui| {
                                if ui.button("Удалить цвет").clicked() {
                                    remove = Some(row * 8 + col);
                                    ui.close_menu();
                                }
                            });
                        }
                    });
                }
            });
        if !self.recent.is_empty() {
            ui.small("Недавние");
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.;
                for &c in &self.recent {
                    let (rect, r) = ui.allocate_exact_size(vec2(22., 19.), Sense::click());
                    ui.painter().rect_filled(
                        rect,
                        2.,
                        Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3]),
                    );
                    if *ink == c || r.hovered() {
                        ui.painter().rect_stroke(
                            rect,
                            2.,
                            Stroke::new(1.5_f32, ACCENT),
                            StrokeKind::Inside,
                        );
                    }
                    if r.on_hover_text(hex(c)).clicked() {
                        *ink = c;
                        picked = Some(c);
                    }
                }
            });
        }
        if let Some(c) = picked {
            self.remember(c);
        }
        if let Some(pos) = remove {
            let i = self.active;
            self.change(status, |items| {
                items[i].colors.remove(pos);
            });
        }
    }
}
