use super::*;
use crate::selection::Selection;

const BAYER: [[u8; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];
#[derive(Clone, Copy)]
pub struct Settings {
    pub mirror_x: bool,
    pub mirror_y: bool,
    pub tile: bool,
    pub filled: bool,
    pub secondary: Pixel,
    pub density: u8,
    pub steps: u8,
    pub gradient_dither: bool,
    pub darker: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            mirror_x: false,
            mirror_y: false,
            tile: false,
            filled: false,
            secondary: [42, 49, 65, 255],
            density: 8,
            steps: 8,
            gradient_dither: false,
            darker: false,
        }
    }
}
impl Tool {
    pub fn brush(self) -> bool {
        matches!(
            self,
            Self::Pencil | Self::Eraser | Self::Dither | Self::Shade
        )
    }
    pub fn has_size(self) -> bool {
        self.brush() || matches!(self, Self::Line | Self::Rectangle | Self::Ellipse)
    }
}
pub fn segment(from: Point, to: Point, mut visit: impl FnMut(Point)) {
    let (mut x, mut y) = from;
    let dx = (to.0 - x).abs();
    let dy = -(to.1 - y).abs();
    let sx = (to.0 - x).signum();
    let sy = (to.1 - y).signum();
    let mut err = dx + dy;
    loop {
        visit((x, y));
        if (x, y) == to {
            break;
        }
        let twice = 2 * err;
        if twice >= dy {
            err += dy;
            x += sx;
        }
        if twice <= dx {
            err += dx;
            y += sy;
        }
    }
}
pub struct Raster<'a> {
    pub bounds: Region,
    pub selection: Option<&'a Selection>,
    pub settings: Settings,
    pub ink: Pixel,
    pub size: i32,
}
impl Raster<'_> {
    fn targets(&self, (mut x, mut y): Point, mut put: impl FnMut(Point)) {
        let (w, h) = (self.bounds.w, self.bounds.h);
        if self.settings.tile {
            x = x.rem_euclid(w);
            y = y.rem_euclid(h);
        }
        if !self.bounds.contains((x, y)) {
            return;
        }
        for yy in [
            Some(y),
            (self.settings.mirror_y && y != h - 1 - y).then_some(h - 1 - y),
        ]
        .into_iter()
        .flatten()
        {
            for xx in [
                Some(x),
                (self.settings.mirror_x && x != w - 1 - x).then_some(w - 1 - x),
            ]
            .into_iter()
            .flatten()
            {
                if self.selection.is_none_or(|s| s.contains((xx, yy))) {
                    put((xx, yy));
                }
            }
        }
    }
    fn threshold(&self, x: i32, y: i32) -> u8 {
        let px = if self.settings.mirror_x {
            x.min(self.bounds.w - 1 - x)
        } else {
            x
        };
        let py = if self.settings.mirror_y {
            y.min(self.bounds.h - 1 - y)
        } else {
            y
        };
        BAYER[py as usize % 4][px as usize % 4]
    }
    fn stamp(&self, p: Point, mut put: impl FnMut(Point)) {
        let left = p.0 - self.size / 2;
        let top = p.1 - self.size / 2;
        for y in top..top + self.size {
            for x in left..left + self.size {
                self.targets((x, y), &mut put);
            }
        }
    }
    pub fn stroke(
        &self,
        pixels: &mut Cel,
        from: Point,
        to: Point,
        tool: Tool,
        original: &[Pixel],
        palette: &[Pixel],
    ) -> Option<Region> {
        let mut min = (self.bounds.w, self.bounds.h);
        let mut max = (-1, -1);
        let mut shades = std::collections::HashMap::new();
        segment(from, to, |p| {
            self.stamp(p, |(x, y)| {
                let i = (y * self.bounds.w + x) as usize;
                let color = match tool {
                    Tool::Eraser => [0; 4],
                    Tool::Shade => *shades
                        .entry(original[i])
                        .or_insert_with(|| shade(original[i], palette, self.settings.darker)),
                    Tool::Dither if self.threshold(x, y) < self.settings.density => {
                        self.settings.secondary
                    }
                    _ => self.ink,
                };
                if pixels[i] != color {
                    Rc::make_mut(pixels)[i] = color;
                    min = (min.0.min(x), min.1.min(y));
                    max = (max.0.max(x), max.1.max(y));
                }
            })
        });
        (max.0 >= 0).then(|| Region::between(min, max))
    }
    pub fn shape(&self, pixels: &mut [Pixel], a: Point, b: Point, tool: Tool) {
        let r = Region::between(a, b);
        let mut put = |(x, y): Point| pixels[(y * self.bounds.w + x) as usize] = self.ink;
        if tool == Tool::Line {
            segment(a, b, |p| self.stamp(p, &mut put));
            return;
        }
        if tool == Tool::Rectangle && !self.settings.filled {
            for (start, end) in [
                (a, (b.0, a.1)),
                ((b.0, a.1), b),
                (b, (a.0, b.1)),
                ((a.0, b.1), a),
            ] {
                segment(start, end, |p| self.stamp(p, &mut put));
            }
            return;
        }
        let ellipse = |x: i32, y: i32, inset: i32| {
            let (w, h) = (r.w - 2 * inset, r.h - 2 * inset);
            if w <= 0 || h <= 0 {
                return false;
            }
            let dx = (2 * (x - r.x) + 1 - r.w) as f64 / w as f64;
            let dy = (2 * (y - r.y) + 1 - r.h) as f64 / h as f64;
            dx * dx + dy * dy <= 1.
        };
        for y in r.y..r.y + r.h {
            for x in r.x..r.x + r.w {
                if tool == Tool::Rectangle
                    || ellipse(x, y, 0) && (self.settings.filled || !ellipse(x, y, self.size))
                {
                    self.targets((x, y), &mut put);
                }
            }
        }
    }
    pub fn gradient(&self, pixels: &mut [Pixel], a: Point, b: Point) {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let norm = dx * dx + dy * dy;
        if norm == 0 {
            return;
        }
        let bands = f32::from(self.settings.steps - 1);
        let start = (a.0.rem_euclid(self.bounds.w), a.1.rem_euclid(self.bounds.h));
        // For a drag across a seam, sample the periodic copy nearest the drag midpoint.
        let offset = |v: i32, s: i32, delta: i32, n: i32| {
            let d = v - s;
            if self.settings.tile && !(0..n).contains(&(s + delta)) {
                d + ((delta as f32 / 2. - d as f32) / n as f32).round() as i32 * n
            } else {
                d
            }
        };
        for y in 0..self.bounds.h {
            for x in 0..self.bounds.w {
                if self.selection.is_some_and(|s| !s.contains((x, y))) {
                    continue;
                }
                // Reflect the half containing the initial point onto the opposite half.
                let reflect = |v: i32, n: i32, s: i32, on: bool| {
                    if !on {
                        v
                    } else if s * 2 < n {
                        v.min(n - 1 - v)
                    } else {
                        v.max(n - 1 - v)
                    }
                };
                let px = reflect(x, self.bounds.w, start.0, self.settings.mirror_x);
                let py = reflect(y, self.bounds.h, start.1, self.settings.mirror_y);
                let t = ((offset(px, start.0, dx, self.bounds.w) * dx
                    + offset(py, start.1, dy, self.bounds.h) * dy) as f32
                    / norm as f32)
                    .clamp(0., 1.);
                let level = t * bands;
                let t = if self.settings.gradient_dither {
                    (level.floor()
                        + f32::from(level.fract() > (self.threshold(x, y) as f32 + 0.5) / 16.))
                        / bands
                } else {
                    level.round() / bands
                };
                pixels[(y * self.bounds.w + x) as usize] = std::array::from_fn(|i| {
                    (self.ink[i] as f32 * (1. - t) + self.settings.secondary[i] as f32 * t).round()
                        as u8
                });
            }
        }
    }
}
fn shade(color: Pixel, palette: &[Pixel], darker: bool) -> Pixel {
    if color[3] == 0 {
        return color;
    }
    let luminance = |p: Pixel| 2126 * p[0] as i32 + 7152 * p[1] as i32 + 722 * p[2] as i32;
    let l = luminance(color);
    let best = palette
        .iter()
        .filter(|&&p| {
            p[3] > 0
                && if darker {
                    luminance(p) < l
                } else {
                    luminance(p) > l
                }
        })
        .min_by_key(|p| {
            (0..3)
                .map(|i| (p[i] as i32 - color[i] as i32).pow(2))
                .sum::<i32>()
        });
    best.map_or(color, |p| [p[0], p[1], p[2], color[3]])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stroke_across_tile_seam_does_not_connect_through_center() {
        let bounds = Region {
            x: 0,
            y: 0,
            w: 8,
            h: 1,
        };
        let raster = Raster {
            bounds,
            selection: None,
            settings: Settings {
                tile: true,
                ..Default::default()
            },
            ink: [255; 4],
            size: 1,
        };
        let mut pixels = Rc::new(vec![[0; 4]; 8]);
        let area = raster.stroke(&mut pixels, (7, 0), (8, 0), Tool::Pencil, &[], &[]);
        assert!(area == Some(bounds));
        assert!(raster
            .stroke(&mut pixels, (7, 0), (8, 0), Tool::Pencil, &[], &[])
            .is_none());
        assert_eq!(
            pixels.as_slice(),
            [[255; 4], [0; 4], [0; 4], [0; 4], [0; 4], [0; 4], [0; 4], [255; 4]]
        );
    }
    #[test]
    fn wand_mask_preserves_hole_in_selection() {
        let bounds = Region {
            x: 0,
            y: 0,
            w: 3,
            h: 3,
        };
        let mut pixels = [[255; 4]; 9];
        pixels[4] = [0; 4];
        let mask = crate::selection::connected(&pixels, bounds, (0, 0), None, false);
        let selection = Selection::from_mask(&mask, 3).unwrap();
        assert!(!selection.contains((1, 1)));
        assert!(selection.contains((2, 2)));
    }
}
