use super::*;
use crate::{paint::Raster, selection::connected};

#[derive(Clone)]
pub struct Patch {
    shape: Selection,
    pixels: Vec<Pixel>,
}
impl Patch {
    fn read(cel: &[Pixel], stride: usize, shape: Selection) -> Self {
        let r = shape.area;
        let mut pixels = Vec::with_capacity((r.w * r.h) as usize);
        for y in r.y..r.y + r.h {
            for x in r.x..r.x + r.w {
                pixels.push(if shape.contains((x, y)) {
                    cel[y as usize * stride + x as usize]
                } else {
                    [0; 4]
                });
            }
        }
        Self { shape, pixels }
    }
    fn place(&self, pixels: &mut [Pixel], bounds: Region, at: Point, wrap: bool) {
        let r = self.shape.area;
        for y in 0..r.h {
            for x in 0..r.w {
                let mut p = (at.0 + x, at.1 + y);
                if wrap {
                    p = (p.0.rem_euclid(bounds.w), p.1.rem_euclid(bounds.h));
                }
                if bounds.contains(p) {
                    let i = (p.1 * bounds.w + p.0) as usize;
                    pixels[i] = over(pixels[i], self.pixels[(y * r.w + x) as usize]);
                }
            }
        }
    }
    fn selection_at(&self, at: Point, bounds: Region) -> Option<Selection> {
        let mut s = self.shape.clone();
        s.area.x = at.0;
        s.area.y = at.1;
        if s.area.x + s.area.w <= bounds.w && s.area.y + s.area.h <= bounds.h {
            return Some(s);
        }
        let mask: Vec<_> = (0..bounds.h)
            .flat_map(|y| (0..bounds.w).map(move |x| (x, y)))
            .map(|p| s.contains(p))
            .collect();
        Selection::from_mask(&mask, bounds.w as usize)
    }
}
enum DragKind {
    Select,
    Move { patch: Patch, whole: bool },
    Paint(Tool),
}
pub struct Drag {
    kind: DragKind,
    start: Point,
    last: Option<Point>,
    original: Cel,
    recorded: bool,
}
fn clear(pixels: &mut [Pixel], stride: usize, s: &Selection) {
    let r = s.area;
    for y in r.y..r.y + r.h {
        for x in r.x..r.x + r.w {
            if s.contains((x, y)) {
                pixels[y as usize * stride + x as usize] = [0; 4];
            }
        }
    }
}

impl Studio {
    pub fn cancel_gesture(&mut self) {
        self.drag = None;
    }
    fn editable(&mut self) -> bool {
        if self.project.doc().layers[self.layer].locked {
            self.status = "Слой заблокирован".into();
            return false;
        }
        if self.project.doc().layers[self.layer].visible {
            true
        } else {
            self.status = "Сначала включите видимость выбранного слоя".into();
            false
        }
    }
    fn cel(&self) -> &Cel {
        &self.project.doc().frames[self.selected].cels[self.layer]
    }
    pub fn copy_area(&mut self) {
        if let Some(s) = self.selection.clone() {
            self.status = format!("Скопировано {} × {} px", s.area.w, s.area.h);
            self.clipboard = Some(Patch::read(self.cel(), self.project.doc().w, s));
        }
    }
    pub fn delete_area(&mut self) {
        if let Some(s) = self.selection.clone() {
            if !self.editable() {
                return;
            }
            self.record();
            let stride = self.project.doc().w;
            clear(
                Rc::make_mut(&mut self.project.doc_mut().frames[self.selected].cels[self.layer])
                    .as_mut_slice(),
                stride,
                &s,
            );
        }
    }
    pub fn paste_area(&mut self) {
        if self.clipboard.is_none() || !self.editable() {
            return;
        }
        self.cancel_gesture();
        self.record();
        let bounds = self.project.doc().bounds();
        let patch = self.clipboard.as_ref().unwrap();
        let r = patch.shape.area;
        let (x, y) = self
            .selection
            .as_ref()
            .map(|s| (s.area.x, s.area.y))
            .or(self.cursor)
            .unwrap_or((0, 0));
        let at = (
            x.clamp(0, (bounds.w - r.w).max(0)),
            y.clamp(0, (bounds.h - r.h).max(0)),
        );
        patch.place(
            Rc::make_mut(&mut self.project.doc_mut().frames[self.selected].cels[self.layer])
                .as_mut_slice(),
            bounds,
            at,
            false,
        );
        self.selection = patch.selection_at(at, bounds);
        self.tool = Tool::Select;
    }
    pub fn outline(&mut self, composite: bool) {
        if !self.editable() {
            return;
        }
        let bounds = self.project.doc().bounds();
        let source = if composite {
            Rc::new(
                self.project
                    .doc()
                    .composite(&self.project.doc().frames[self.selected]),
            )
        } else {
            self.cel().clone()
        };
        let mut out = self.cel().as_ref().clone();
        for y in 0..bounds.h {
            for x in 0..bounds.w {
                let i = (y * bounds.w + x) as usize;
                if source[i][3] != 0 || self.selection.as_ref().is_some_and(|s| !s.contains((x, y)))
                {
                    continue;
                }
                let touches = [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)]
                    .into_iter()
                    .any(|(mut xx, mut yy)| {
                        if self.paint.tile {
                            xx = xx.rem_euclid(bounds.w);
                            yy = yy.rem_euclid(bounds.h);
                        }
                        bounds.contains((xx, yy)) && source[(yy * bounds.w + xx) as usize][3] != 0
                    });
                if touches {
                    out[i] = self.ink;
                }
            }
        }
        if out != **self.cel() {
            self.record();
            self.project.doc_mut().frames[self.selected].cels[self.layer] = Rc::new(out);
        }
    }
    pub fn start_edit(&mut self, raw: Point) {
        self.cancel_gesture();
        self.playing = false;
        let bounds = self.project.doc().bounds();
        let p = (raw.0.rem_euclid(bounds.w), raw.1.rem_euclid(bounds.h));
        let idx = (p.1 * bounds.w + p.0) as usize;
        if !matches!(self.tool, Tool::Select | Tool::Pick | Tool::Wand) && !self.editable() {
            return;
        }
        if matches!(self.tool, Tool::Gradient | Tool::Dither) {
            self.palettes.remember(self.paint.secondary);
        }
        if matches!(
            self.tool,
            Tool::Pencil
                | Tool::Gradient
                | Tool::Dither
                | Tool::Fill
                | Tool::Replace
                | Tool::Line
                | Tool::Rectangle
                | Tool::Ellipse
        ) {
            self.palettes.remember(self.ink);
        }
        let original = self.cel().clone();
        let kind = match self.tool {
            Tool::Pick => {
                self.ink = self.project.doc().frames[self.selected]
                    .cels
                    .iter()
                    .zip(&self.project.doc().layers)
                    .filter(|(_, l)| l.visible)
                    .fold([0; 4], |acc, (cel, layer)| {
                        layer.composite_pixel(acc, cel[idx])
                    });
                self.palettes.remember(self.ink);
                return;
            }
            Tool::Wand => {
                let bits = connected(&original, bounds, p, None, self.paint.tile);
                self.selection = Selection::from_mask(&bits, self.project.doc().w);
                return;
            }
            Tool::Replace => {
                let old = original[idx];
                if old == self.ink {
                    return;
                }
                self.record();
                for pixel in
                    Rc::make_mut(&mut self.project.doc_mut().frames[self.selected].cels[self.layer])
                        .iter_mut()
                {
                    if *pixel == old {
                        *pixel = self.ink;
                    }
                }
                return;
            }
            Tool::Fill => {
                let mut out = (*original).clone();
                for y in [Some(p.1), self.paint.mirror_y.then_some(bounds.h - 1 - p.1)]
                    .into_iter()
                    .flatten()
                {
                    for x in [Some(p.0), self.paint.mirror_x.then_some(bounds.w - 1 - p.0)]
                        .into_iter()
                        .flatten()
                    {
                        if out[(y * bounds.w + x) as usize] == self.ink {
                            continue;
                        }
                        let bits = connected(
                            &original,
                            bounds,
                            (x, y),
                            self.selection.as_ref(),
                            self.paint.tile,
                        );
                        for (pixel, set) in out.iter_mut().zip(bits) {
                            if set {
                                *pixel = self.ink;
                            }
                        }
                    }
                }
                if out != *original {
                    self.record();
                    self.project.doc_mut().frames[self.selected].cels[self.layer] = Rc::new(out);
                }
                return;
            }
            Tool::Move | Tool::Select => {
                if self.tool == Tool::Select
                    && !self.selection.as_ref().is_some_and(|s| s.contains(p))
                {
                    DragKind::Select
                } else {
                    if !self.editable() {
                        return;
                    }
                    let whole = self.selection.is_none();
                    let shape = self
                        .selection
                        .clone()
                        .unwrap_or_else(|| Selection::rect(bounds));
                    DragKind::Move {
                        patch: Patch::read(&original, self.project.doc().w, shape),
                        whole,
                    }
                }
            }
            tool => DragKind::Paint(tool),
        };
        self.drag = Some(Drag {
            kind,
            start: raw,
            last: None,
            original,
            recorded: false,
        });
    }
    pub fn update_edit(
        &mut self,
        ctx: &Context,
        hit: Option<Point>,
        clamped: Option<Point>,
        down: bool,
        square: bool,
    ) {
        let Some(mut drag) = self.drag.take() else {
            return;
        };
        let bounds = self.project.doc().bounds();
        let brush = matches!(drag.kind,DragKind::Paint(t) if t.brush());
        let at = if brush { hit } else { clamped };
        let at = at.map(|p| {
            if square && matches!(drag.kind, DragKind::Paint(Tool::Ellipse | Tool::Rectangle)) {
                let (dx, dy) = (p.0 - drag.start.0, p.1 - drag.start.1);
                let size = dx.abs().max(dy.abs());
                (
                    drag.start.0 + if dx < 0 { -size } else { size },
                    drag.start.1 + if dy < 0 { -size } else { size },
                )
            } else {
                p
            }
        });
        if let Some(p) = at.filter(|p| Some(*p) != drag.last) {
            let delta = (p.0 - drag.start.0, p.1 - drag.start.1);
            match &drag.kind {
                DragKind::Select => {
                    let a = (
                        drag.start.0.rem_euclid(bounds.w),
                        drag.start.1.rem_euclid(bounds.h),
                    );
                    let b = (
                        (a.0 + delta.0).clamp(0, bounds.w - 1),
                        (a.1 + delta.1).clamp(0, bounds.h - 1),
                    );
                    self.selection = Some(Selection::rect(Region::between(a, b)));
                }
                DragKind::Move { patch, whole } => {
                    let r = patch.shape.area;
                    let mut dest = (r.x + delta.0, r.y + delta.1);
                    if !whole {
                        dest = (
                            dest.0.clamp(0, bounds.w - r.w),
                            dest.1.clamp(0, bounds.h - r.h),
                        );
                    }
                    if dest != (r.x, r.y) || drag.recorded {
                        if !drag.recorded {
                            self.record();
                            drag.recorded = true;
                        }
                        let mut out = (*drag.original).clone();
                        clear(&mut out, self.project.doc().w, &patch.shape);
                        patch.place(&mut out, bounds, dest, *whole && self.paint.tile);
                        self.project.doc_mut().frames[self.selected].cels[self.layer] =
                            Rc::new(out);
                        if !whole {
                            self.selection = patch.selection_at(dest, bounds);
                        }
                    }
                }
                DragKind::Paint(tool) if brush => {
                    // Validate the cached composite before applying a partial texture update.
                    self.texture(ctx, self.selected);
                    let previous = Rc::downgrade(self.cel());
                    let raster = Raster {
                        bounds,
                        selection: self.selection.as_ref(),
                        settings: self.paint,
                        ink: self.ink,
                        size: self.brush_size(),
                    };
                    let stroke = |cel: &mut Cel| {
                        raster.stroke(
                            cel,
                            drag.last.unwrap_or(p),
                            p,
                            *tool,
                            &drag.original,
                            self.palettes.colors(),
                        )
                    };
                    let changed = if drag.recorded {
                        stroke(&mut self.project.doc_mut().frames[self.selected].cels[self.layer])
                    } else {
                        let mut cel = self.cel().clone();
                        let changed = stroke(&mut cel);
                        if changed.is_some() {
                            self.record();
                            drag.recorded = true;
                            self.project.doc_mut().frames[self.selected].cels[self.layer] = cel;
                        }
                        changed
                    };
                    if let Some(area) = changed {
                        self.update_brush_textures(area, previous);
                    }
                }
                DragKind::Paint(tool) => {
                    if *tool != Tool::Gradient || p != drag.start || drag.recorded {
                        if !drag.recorded {
                            self.record();
                            drag.recorded = true;
                        }
                        let raster = Raster {
                            bounds,
                            selection: self.selection.as_ref(),
                            settings: self.paint,
                            ink: self.ink,
                            size: self.brush_size(),
                        };
                        let cel =
                            &mut self.project.doc_mut().frames[self.selected].cels[self.layer];
                        *cel = drag.original.clone();
                        let pixels = Rc::make_mut(cel);
                        if *tool == Tool::Gradient {
                            raster.gradient(pixels, drag.start, p);
                        } else {
                            raster.shape(pixels, drag.start, p, *tool);
                        }
                    }
                }
            }
        }
        drag.last = at;
        if down {
            self.drag = Some(drag);
        }
    }
    pub fn brush_size(&self) -> i32 {
        if self.tool == Tool::Eraser {
            self.eraser_size
        } else {
            self.pencil_size
        }
    }
}
