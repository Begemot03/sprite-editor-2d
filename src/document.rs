use std::rc::Rc;

pub const MAX_SIDE: usize = 512;
pub const MAX_FRAMES: usize = 128;
pub const MAX_LAYERS: usize = 32;
pub const MAX_PIXELS: usize = 8 * 1024 * 1024;
pub type Pixel = [u8; 4];
pub type Cel = Rc<Vec<Pixel>>;
#[derive(Clone)]
pub struct Frame {
    pub cels: Vec<Cel>,
    pub duration_ms: Option<u16>,
}
impl Frame {
    pub fn new(cels: Vec<Cel>) -> Self {
        Self {
            cels,
            duration_ms: None,
        }
    }
}
pub const MAX_DURATION_MS: u16 = 60_000;
pub type Point = (i32, i32);

#[derive(Clone, Copy, PartialEq)]
pub struct Region {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}
impl Region {
    pub fn between(a: Point, b: Point) -> Self {
        Self {
            x: a.0.min(b.0),
            y: a.1.min(b.1),
            w: (a.0 - b.0).abs() + 1,
            h: (a.1 - b.1).abs() + 1,
        }
    }
    pub fn contains(self, (x, y): Point) -> bool {
        (self.x..self.x + self.w).contains(&x) && (self.y..self.y + self.h).contains(&y)
    }
}

#[derive(Clone)]
pub struct Layer {
    pub name: String,
    pub visible: bool,
    pub locked: bool,
    pub opacity: u8,
}
impl Layer {
    pub fn composite_pixel(&self, dst: Pixel, mut src: Pixel) -> Pixel {
        src[3] = ((src[3] as u16 * self.opacity as u16 + 50) / 100) as u8;
        over(dst, src)
    }
    pub fn new(n: usize) -> Self {
        Self {
            name: format!("Слой {n}"),
            visible: true,
            locked: false,
            opacity: 100,
        }
    }
}
#[derive(Clone)]
pub struct Document {
    pub w: usize,
    pub h: usize,
    pub frames: Vec<Frame>,
    pub layers: Vec<Layer>,
    pub fps: u8,
    pub range: Option<(usize, usize)>,
    pub looping: bool,
}

pub fn over(bottom: Pixel, top: Pixel) -> Pixel {
    let a = top[3] as u32;
    if a == 0 {
        return bottom;
    }
    if a == 255 || bottom[3] == 0 {
        return top;
    }
    let b = bottom[3] as u32 * (255 - a);
    let alpha = a * 255 + b;
    let channel =
        |i: usize| ((top[i] as u32 * a * 255 + bottom[i] as u32 * b + alpha / 2) / alpha) as u8;
    [
        channel(0),
        channel(1),
        channel(2),
        ((alpha + 127) / 255) as u8,
    ]
}

impl Document {
    pub fn blank(w: usize, h: usize) -> Self {
        Self {
            w,
            h,
            frames: vec![Frame::new(vec![Rc::new(vec![[0; 4]; w * h])])],
            layers: vec![Layer::new(1)],
            fps: 8,
            range: None,
            looping: true,
        }
    }
    pub fn empty_frame(&self) -> Frame {
        Frame::new(vec![
            Rc::new(vec![[0; 4]; self.w * self.h]);
            self.layers.len()
        ])
    }
    pub fn bounds(&self) -> Region {
        Region {
            x: 0,
            y: 0,
            w: self.w as i32,
            h: self.h as i32,
        }
    }
    pub fn pixel_count(&self) -> usize {
        self.w * self.h * self.frames.len() * self.layers.len()
    }
    pub fn fits(&self, frames: usize, layers: usize) -> bool {
        frames <= MAX_FRAMES
            && layers <= MAX_LAYERS
            && self.w * self.h * frames * layers <= MAX_PIXELS
    }
    pub fn composite(&self, frame: &Frame) -> Vec<Pixel> {
        self.composite_region(frame, self.bounds())
    }
    pub fn composite_region(&self, frame: &Frame, area: Region) -> Vec<Pixel> {
        let width = area.w as usize;
        let mut out = vec![[0; 4]; width * area.h as usize];
        for (cel, layer) in frame.cels.iter().zip(&self.layers) {
            if layer.visible {
                for (row, dst) in out.chunks_exact_mut(width).enumerate() {
                    let start = (area.y as usize + row) * self.w + area.x as usize;
                    for (dst, src) in dst.iter_mut().zip(&cel[start..start + width]) {
                        *dst = layer.composite_pixel(*dst, *src);
                    }
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fill_stays_on_one_side_of_stroke() {
        let doc = Document::blank(4, 3);
        let mut cel = vec![[0; 4]; 12];
        let raster = crate::paint::Raster {
            bounds: doc.bounds(),
            selection: None,
            settings: Default::default(),
            ink: [255; 4],
            size: 1,
        };
        raster.shape(&mut cel, (2, 2), (2, 0), crate::Tool::Line);
        let mask = crate::selection::connected(&cel, doc.bounds(), (0, 0), None, false);
        for (p, set) in cel.iter_mut().zip(mask) {
            if set {
                *p = [80; 4];
            }
        }
        for row in cel.chunks_exact(4) {
            assert_eq!(row, &[[80; 4], [80; 4], [255; 4], [0; 4]]);
        }
    }
    #[test]
    fn transparent_and_translucent_layers() {
        assert_eq!(over([255, 0, 0, 255], [0, 0, 255, 128]), [127, 0, 128, 255]);
        assert_eq!(over([1, 2, 3, 4], [5, 6, 7, 0]), [1, 2, 3, 4]);
    }
}
