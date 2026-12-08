#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod animation;
mod canvas;
mod clips;
mod document;
mod edit;
mod files;
mod layers;
mod paint;
mod palette;
mod project;
use project::Project;
mod selection;
mod timeline;
mod tool_button;
use selection::Selection;
mod panels;

use document::*;
use eframe::egui::{self, Color32, Context, Key, Modifiers, TextureHandle, Vec2, ViewportCommand};
use std::{
    path::PathBuf,
    rc::{Rc, Weak},
    time::Instant,
};

const ACCENT: Color32 = Color32::from_rgb(137, 185, 224);
const PANEL: Color32 = Color32::from_rgb(33, 35, 39);

#[derive(Clone, Copy, PartialEq)]
enum Tool {
    Pencil,
    Eraser,
    Fill,
    Pick,
    Line,
    Rectangle,
    Select,
    Ellipse,
    Move,
    Wand,
    Replace,
    Dither,
    Gradient,
    Shade,
}
#[derive(Clone, Copy)]
enum Action {
    New,
    Open,
    Import,
    Close,
}
struct Snapshot {
    project: Project,
    layer: usize,
    selection: Option<Selection>,
    selected: usize,
    version: u64,
}

struct Studio {
    project: Project,
    layer: usize,
    selection: Option<Selection>,
    selected: usize,
    tool: Tool,
    ink: Pixel,
    pencil_size: i32,
    eraser_size: i32,
    drag: Option<edit::Drag>,
    clipboard: Option<edit::Patch>,
    palettes: palette::Palettes,
    layer_name: Option<String>,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    version: u64,
    saved: u64,
    serial: u64,
    path: Option<PathBuf>,
    status: String,
    checker: TextureHandle,
    light_checker: bool,
    textures: std::collections::HashMap<usize, (Vec<(Weak<Vec<Pixel>>, u8)>, TextureHandle)>,
    grid: bool,
    onion: bool,
    onion_before: usize,
    onion_after: usize,
    onion_opacity: u8,
    preview: animation::Preview,
    zoom: f32,
    timeline_open: bool,
    clip_dialog: Option<clips::ClipDialog>,
    reveal_clip: bool,
    thumbnail_cache: Vec<(Weak<Vec<Pixel>>, TextureHandle)>,
    opacity_edit: bool,
    pan: Vec2,
    paint: paint::Settings,
    cursor: Option<Point>,
    playing: bool,
    tick: Instant,
    confirm: Option<Action>,
    new_size: Option<[usize; 2]>,
    closing: bool,
}

fn checker_image(light: bool) -> egui::ColorImage {
    let (dark, bright) = if light { (194, 218) } else { (62, 68) };
    let a = Color32::from_gray(dark);
    let b = Color32::from_gray(bright);
    egui::ColorImage {
        size: [2, 2],
        pixels: vec![a, b, b, a],
    }
}

impl Studio {
    fn new(ctx: &Context) -> Self {
        let mut style = (*ctx.style()).clone();
        style.visuals = egui::Visuals::dark();
        style.visuals.panel_fill = PANEL;
        style.visuals.window_fill = PANEL;
        style.visuals.widgets.noninteractive.bg_stroke.color = Color32::from_gray(63);
        style.visuals.selection.bg_fill = Color32::from_rgb(53, 78, 102);
        let widgets = &mut style.visuals.widgets;
        widgets.noninteractive.fg_stroke.color = Color32::from_rgb(214, 219, 226);
        widgets.inactive.fg_stroke.color = Color32::from_rgb(213, 219, 226);
        widgets.inactive.weak_bg_fill = Color32::from_rgb(44, 47, 53);
        widgets.hovered.weak_bg_fill = Color32::from_rgb(61, 68, 79);
        widgets.active.weak_bg_fill = Color32::from_rgb(56, 78, 98);
        style.visuals.selection.stroke = egui::Stroke::new(1.0_f32, ACCENT);
        style.spacing.item_spacing = Vec2::new(8., 6.);
        style.spacing.button_padding = Vec2::new(9., 5.);
        ctx.set_style(style);
        let (palettes, status) = palette::Palettes::load();
        Self {
            palettes,
            layer_name: None,
            layer: 0,
            selection: None,
            drag: None,
            clipboard: None,
            pencil_size: 1,
            eraser_size: 1,
            project: Document::blank(32, 32).into(),
            selected: 0,
            tool: Tool::Pencil,
            ink: [158, 210, 188, 255],
            undo: vec![],
            redo: vec![],
            version: 0,
            saved: 0,
            serial: 0,
            path: None,
            status,
            checker: ctx.load_texture(
                "checker",
                checker_image(false),
                egui::TextureOptions::NEAREST_REPEAT,
            ),
            light_checker: false,
            textures: Default::default(),
            grid: true,
            onion: false,
            onion_before: 1,
            onion_after: 1,
            onion_opacity: 35,
            preview: Default::default(),
            zoom: 1.,
            timeline_open: true,
            clip_dialog: None,
            reveal_clip: false,
            thumbnail_cache: vec![],
            opacity_edit: false,
            pan: Vec2::ZERO,
            paint: Default::default(),
            cursor: None,
            playing: false,
            tick: Instant::now(),
            confirm: None,
            new_size: None,
            closing: false,
        }
    }
    fn snapshot(&self) -> Snapshot {
        Snapshot {
            project: self.project.clone(),
            layer: self.layer,
            selection: self.selection.clone(),
            selected: self.selected,
            version: self.version,
        }
    }
    fn record(&mut self) {
        if self.undo.len() >= 48 {
            self.undo.remove(0);
        }
        self.undo.push(self.snapshot());
        self.redo.clear();
        self.serial += 1;
        self.version = self.serial;
        self.playing = false;
    }
    fn history(&mut self, redo: bool) {
        let entry = if redo {
            self.redo.pop()
        } else {
            self.undo.pop()
        };
        if let Some(entry) = entry {
            let current = self.snapshot();
            if redo {
                self.undo.push(current);
            } else {
                self.redo.push(current);
            }
            self.project = entry.project;
            self.reset_clip_view();
            self.layer = entry.layer;
            self.selection = entry.selection;
            self.selected = entry.selected;
            self.version = entry.version;
        }
    }
    fn replace(&mut self, project: Project, path: Option<PathBuf>, imported: bool) {
        self.project = project;
        self.reset_clip_view();
        self.path = path;
        self.undo.clear();
        self.redo.clear();
        self.version = 0;
        self.saved = if imported { u64::MAX } else { 0 };
        self.playing = false;

        self.fit();
        self.status = "Готово".into();
    }
    fn fit(&mut self) {
        self.zoom = 1.;
        self.pan = Vec2::ZERO;
    }
    fn name(&self) -> &str {
        self.path
            .as_ref()
            .and_then(|p| p.file_name()?.to_str())
            .unwrap_or("Без названия")
    }
    fn dialog(ext: &str) -> rfd::FileDialog {
        rfd::FileDialog::new().add_filter(
            if ext == "png" {
                "Изображение PNG"
            } else {
                "Проект Sprite Studio"
            },
            &[ext],
        )
    }
    fn save(&mut self, save_as: bool) -> bool {
        let path = if save_as || self.path.is_none() {
            Self::dialog("sprx")
                .set_file_name(
                    self.path
                        .as_ref()
                        .and_then(|p| p.file_name()?.to_str())
                        .unwrap_or("sprite.sprx"),
                )
                .save_file()
        } else {
            self.path.clone()
        };
        let Some(path) = path else { return false };
        match files::save(&path, &self.project) {
            Ok(()) => {
                self.path = Some(path);
                self.saved = self.version;
                self.status = "Проект сохранён".into();
                true
            }
            Err(e) => {
                self.status = format!("Ошибка сохранения: {e}");
                false
            }
        }
    }
    fn export(&mut self, sheet: bool) {
        let base = if sheet { "sheet" } else { "frame" };
        let name = &self.project.animations[self.project.active].name;
        let filename = if name == project::FIRST_NAME && self.project.animations.len() == 1 {
            format!("{base}.png")
        } else {
            let safe = name.replace(['<', '>', ':', '"', '/', '\\', '|', '?', '*'], "_");
            format!("{base}-{safe}.png")
        };
        let Some(path) = Self::dialog("png").set_file_name(filename).save_file() else {
            return;
        };
        let frames = if sheet {
            &self.project.doc().frames[..]
        } else {
            &self.project.doc().frames[self.selected..=self.selected]
        };
        self.status = match files::export(&path, self.project.doc(), frames) {
            Ok(()) => format!("Экспортировано: {}", path.display()),
            Err(e) => format!("Ошибка экспорта: {e}"),
        };
    }
    fn request(&mut self, action: Action, ctx: &Context) {
        self.playing = false;
        if self.version != self.saved {
            self.confirm = Some(action);
        } else {
            self.perform(action, ctx);
        }
    }
    fn perform(&mut self, action: Action, ctx: &Context) {
        match action {
            Action::New => self.new_size = Some([32, 32]),
            Action::Close => {
                self.closing = true;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            Action::Import | Action::Open => {
                let png = matches!(action, Action::Import);
                let Some(path) = Self::dialog(if png { "png" } else { "sprx" }).pick_file() else {
                    return;
                };
                match if png {
                    files::png(&path).map(Project::from)
                } else {
                    files::load(&path)
                } {
                    Ok(doc) => self.replace(doc, if png { None } else { Some(path) }, png),
                    Err(e) => self.status = format!("Ошибка открытия: {e}"),
                }
            }
        }
    }
    fn insert(&mut self, frame: Frame) {
        if !self.project.fits(
            self.project.doc().frames.len() + 1,
            self.project.doc().layers.len(),
        ) {
            self.status = "Достигнут лимит кадров проекта".into();
            return;
        }
        self.record();
        self.selected += 1;
        self.project.doc_mut().insert_frame(self.selected, frame);
    }
    fn import_frame(&mut self) {
        if self.project.doc().layers[self.layer].locked {
            self.status = "Слой заблокирован".into();
            return;
        }
        let Some(path) = Self::dialog("png").pick_file() else {
            return;
        };
        match files::png(&path) {
            Ok(mut doc) if (doc.w, doc.h) == (self.project.doc().w, self.project.doc().h) => {
                let mut frame = self.project.doc().empty_frame();
                frame.cels[self.layer] = doc.frames.remove(0).cels.remove(0);
                self.insert(frame)
            }
            Ok(_) => {
                self.status = format!(
                    "Для кадра нужен PNG размером {} × {} px",
                    self.project.doc().w,
                    self.project.doc().h
                )
            }
            Err(e) => self.status = format!("Ошибка импорта: {e}"),
        }
    }
    fn toggle_play(&mut self) {
        self.playing = !self.playing && self.project.doc().frames.len() > 1;
        let (a, b) = self.project.doc().playback_range();
        if self.playing
            && (!(a..=b).contains(&self.selected)
                || self.selected == b && !self.project.doc().looping)
        {
            self.selected = a;
        }
        self.tick = Instant::now();
    }
    fn shortcuts(&mut self, ctx: &Context) {
        if ctx.wants_keyboard_input() || self.drag.is_some() {
            return;
        }
        let pressed = |mods, key| ctx.input_mut(|i| i.consume_key(mods, key));
        if self.project.animations.len() > 1 {
            let n = self.project.animations.len();
            if pressed(Modifiers::ALT, Key::ArrowRight) {
                self.switch_clip((self.project.active + 1) % n);
            }
            if pressed(Modifiers::ALT, Key::ArrowLeft) {
                self.switch_clip((self.project.active + n - 1) % n);
            }
        }
        if pressed(Modifiers::COMMAND | Modifiers::SHIFT, Key::S) {
            self.save(true);
        } else if pressed(Modifiers::COMMAND, Key::S) {
            self.save(false);
        }
        if pressed(Modifiers::COMMAND, Key::O) {
            self.request(Action::Open, ctx);
        }
        if pressed(Modifiers::COMMAND, Key::N) {
            self.request(Action::New, ctx);
        }
        if pressed(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z)
            || pressed(Modifiers::COMMAND, Key::Y)
        {
            self.history(true);
        } else if pressed(Modifiers::COMMAND, Key::Z) {
            self.history(false);
        }
        if ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Copy))) {
            self.copy_area();
        }
        // On Windows egui-winit consumes the press when the system clipboard is empty.
        // The release still arrives, so the editor's pixel clipboard works independently.
        if ctx.input(|i| {
            i.events.iter().any(|e| {
                matches!(e,egui::Event::Key{
            key:Key::V,pressed:false,modifiers,..} if modifiers.command)
            })
        }) {
            self.paste_area();
        }
        if self.tool.has_size() {
            let size = if self.tool == Tool::Eraser {
                &mut self.eraser_size
            } else {
                &mut self.pencil_size
            };
            if pressed(Modifiers::NONE, Key::OpenBracket) {
                *size = (*size - 1).max(1);
            }
            if pressed(Modifiers::NONE, Key::CloseBracket) {
                *size = (*size + 1).min(32);
            }
        }
        if pressed(Modifiers::NONE, Key::X) {
            std::mem::swap(&mut self.ink, &mut self.paint.secondary);
        }
        if pressed(Modifiers::NONE, Key::Delete) {
            self.delete_area();
        }
        if pressed(Modifiers::COMMAND | Modifiers::SHIFT, Key::D) {
            self.insert(self.project.doc().frames[self.selected].clone());
        } else if pressed(Modifiers::NONE, Key::Escape) || pressed(Modifiers::COMMAND, Key::D) {
            self.cancel_gesture();
            self.selection = None;
        }
        for (key, tool) in [
            (Key::B, Tool::Pencil),
            (Key::E, Tool::Eraser),
            (Key::G, Tool::Fill),
            (Key::I, Tool::Pick),
            (Key::M, Tool::Select),
            (Key::L, Tool::Line),
            (Key::R, Tool::Rectangle),
            (Key::O, Tool::Ellipse),
            (Key::V, Tool::Move),
            (Key::W, Tool::Wand),
            (Key::D, Tool::Dither),
        ] {
            if pressed(Modifiers::NONE, key) {
                self.cancel_gesture();
                self.tool = tool;
            }
        }
        if pressed(Modifiers::NONE, Key::Space) {
            self.toggle_play();
        }
    }
    fn update_brush_textures(&mut self, area: Region, previous: Weak<Vec<Pixel>>) {
        let doc = self.project.doc();
        let frame = &doc.frames[self.selected];
        let cel = &frame.cels[self.layer];
        let size = [area.w as usize, area.h as usize];
        let pos = [area.x as usize, area.y as usize];
        let pixels = doc.composite_region(frame, area);
        let (sources, texture) = self.textures.get_mut(&self.selected).unwrap();
        let slot = doc.layers[..self.layer]
            .iter()
            .filter(|l| l.visible)
            .count();
        sources[slot].0 = Rc::downgrade(cel);
        texture.set_partial(
            pos,
            egui::ColorImage::from_rgba_unmultiplied(size, pixels.as_flattened()),
            egui::TextureOptions::NEAREST,
        );

        // A duplicated layer can still be displaying the old thumbnail.
        if frame
            .cels
            .iter()
            .any(|c| Rc::as_ptr(c) == previous.as_ptr())
        {
            return;
        }
        if let Some((key, texture)) = self
            .thumbnail_cache
            .iter_mut()
            .find(|(key, _)| key.ptr_eq(&previous))
        {
            let mut pixels = Vec::with_capacity(size[0] * size[1]);
            for y in pos[1]..pos[1] + size[1] {
                let start = y * doc.w + pos[0];
                pixels.extend_from_slice(&cel[start..start + size[0]]);
            }
            texture.set_partial(
                pos,
                egui::ColorImage::from_rgba_unmultiplied(size, pixels.as_flattened()),
                egui::TextureOptions::NEAREST,
            );
            *key = Rc::downgrade(cel);
        }
    }
    fn texture(&mut self, ctx: &Context, i: usize) -> egui::TextureId {
        let frame = &self.project.doc().frames[i];
        let visible = || {
            frame
                .cels
                .iter()
                .zip(&self.project.doc().layers)
                .filter(|(_, l)| l.visible)
                .map(|(cel, layer)| (cel, layer.opacity))
        };
        if let Some((sources, tex)) = self.textures.get(&i) {
            if sources
                .iter()
                .map(|(w, a)| (w.as_ptr(), *a))
                .eq(visible().map(|(c, a)| (Rc::as_ptr(c), a)))
            {
                return tex.id();
            }
        }
        let image = egui::ColorImage::from_rgba_unmultiplied(
            [self.project.doc().w, self.project.doc().h],
            self.project.doc().composite(frame).as_flattened(),
        );
        let tex = ctx.load_texture("frame", image, egui::TextureOptions::NEAREST);
        let id = tex.id();
        self.textures.insert(
            i,
            (visible().map(|(c, a)| (Rc::downgrade(c), a)).collect(), tex),
        );
        id
    }
}

impl eframe::App for Studio {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        if ctx.input(|i| i.viewport().close_requested())
            && self.version != self.saved
            && !self.closing
        {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.confirm = Some(Action::Close);
        }
        if self.confirm.is_none() && self.new_size.is_none() && self.clip_dialog.is_none() {
            self.shortcuts(ctx);
        }
        if self.playing {
            if let Some(wait) =
                self.project
                    .doc()
                    .advance(&mut self.selected, &mut self.tick, Instant::now())
            {
                ctx.request_repaint_after(wait);
            } else {
                self.playing = false;
            }
        }
        self.bar(ctx);
        let mut status = egui::TopBottomPanel::bottom("status")
            .exact_height(30.)
            .show(ctx, |ui| {
                ui.new_child(egui::UiBuilder::new().max_rect(ui.max_rect()))
            })
            .inner;
        self.timeline(ctx);
        self.inspector(ctx);
        self.layers_panel(ctx);
        let scale = self.canvas(ctx);
        self.status_bar(&mut status, scale);
        self.dialogs(ctx);
        if self.confirm.is_none() && self.new_size.is_none() {
            self.clip_dialog_ui(ctx);
        }
        self.show_preview(ctx);
        self.thumbnail_cache.retain(|(w, _)| {
            self.project.doc().frames[self.selected]
                .cels
                .iter()
                .any(|c| w.as_ptr() == Rc::as_ptr(c))
        });
        self.textures
            .retain(|i, _| *i < self.project.doc().frames.len());
    }
}

fn main() -> eframe::Result {
    eframe::run_native(
        "Sprite Studio",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_icon(
                    eframe::icon_data::from_png_bytes(include_bytes!(
                        "../assets/sprite-studio.png"
                    ))
                    .expect("embedded application icon"),
                )
                .with_inner_size([1120., 760.])
                .with_min_inner_size([840., 570.]),
            ..Default::default()
        },
        Box::new(|cc| Ok(Box::new(Studio::new(&cc.egui_ctx)))),
    )
}
