use crate::document::*;
use std::rc::Rc;

#[derive(Clone)]
pub struct Selection {
    pub area: Region,
    // Coordinates in the mask are relative to the bounding rectangle.
    mask: Option<Rc<Vec<bool>>>,
    pub edges: Rc<Vec<(Point, Point)>>,
}
impl Selection {
    pub fn rect(area: Region) -> Self {
        let (w, h) = (area.w, area.h);
        Self {
            area,
            mask: None,
            edges: Rc::new(vec![
                ((0, 0), (w, 0)),
                ((w, 0), (w, h)),
                ((w, h), (0, h)),
                ((0, h), (0, 0)),
            ]),
        }
    }
    pub fn contains(&self, p: Point) -> bool {
        let r = self.area;
        r.contains(p)
            && self
                .mask
                .as_ref()
                .is_none_or(|m| m[((p.1 - r.y) * r.w + p.0 - r.x) as usize])
    }
    pub fn from_mask(mask: &[bool], stride: usize) -> Option<Self> {
        let (mut left, mut top, mut right, mut bottom) = (stride, mask.len() / stride, 0, 0);
        for (i, &set) in mask.iter().enumerate() {
            if set {
                let (x, y) = (i % stride, i / stride);
                left = left.min(x);
                right = right.max(x);
                top = top.min(y);
                bottom = bottom.max(y);
            }
        }
        if left > right || top > bottom {
            return None;
        }
        let area = Region::between((left as i32, top as i32), (right as i32, bottom as i32));
        let bits: Vec<_> = (top..=bottom)
            .flat_map(|y| mask[y * stride + left..=y * stride + right].iter().copied())
            .collect();
        if bits.iter().all(|b| *b) {
            return Some(Self::rect(area));
        }
        // Merge adjacent boundary pixels into runs to keep outlines inexpensive.
        let mut edges = Vec::new();
        let (w, h) = (area.w, area.h);
        let inside =
            |x: i32, y: i32| x >= 0 && y >= 0 && x < w && y < h && bits[(y * w + x) as usize];
        for vertical in [false, true] {
            let (across, along) = if vertical { (w, h) } else { (h, w) };
            for row in 0..=across {
                let mut start = None;
                for col in 0..=along {
                    let boundary = if vertical {
                        inside(row - 1, col) != inside(row, col)
                    } else {
                        inside(col, row - 1) != inside(col, row)
                    };
                    if boundary {
                        start.get_or_insert(col);
                    } else if let Some(begin) = start.take() {
                        edges.push(if vertical {
                            ((row, begin), (row, col))
                        } else {
                            ((begin, row), (col, row))
                        });
                    }
                }
            }
        }
        Some(Self {
            area,
            mask: Some(Rc::new(bits)),
            edges: Rc::new(edges),
        })
    }
}

pub fn connected(
    pixels: &[Pixel],
    bounds: Region,
    start: Point,
    selection: Option<&Selection>,
    tile: bool,
) -> Vec<bool> {
    let mut seen = vec![false; pixels.len()];
    let index = |(x, y): Point| (y * bounds.w + x) as usize;
    if selection.is_some_and(|s| !s.contains(start)) {
        return seen;
    }
    let color = pixels[index(start)];
    let mut stack = vec![start];
    seen[index(start)] = true;
    while let Some((x, y)) = stack.pop() {
        for (mut nx, mut ny) in [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)] {
            if tile {
                nx = nx.rem_euclid(bounds.w);
                ny = ny.rem_euclid(bounds.h);
            }
            let p = (nx, ny);
            if !bounds.contains(p) || selection.is_some_and(|s| !s.contains(p)) {
                continue;
            }
            let i = index(p);
            if !seen[i] && pixels[i] == color {
                seen[i] = true;
                stack.push(p);
            }
        }
    }
    seen
}
