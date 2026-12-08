use crate::{
    document::*,
    project::{Animation, Project, FIRST_NAME, MAX_ANIMATIONS},
};
use image::{ImageFormat, ImageReader, RgbaImage};
use std::{
    error::Error,
    fs::File,
    io::{BufReader, BufWriter, Read, Write},
    path::Path,
    rc::Rc,
};
use tempfile::NamedTempFile;

pub type Result<T> = std::result::Result<T, Box<dyn Error>>;
const ANIMATED: &[u8; 8] = b"SPRX0004";
const LAYERED: &[u8; 8] = b"SPRX0002";
const PROPERTIES: &[u8; 8] = b"SPRX0003";

pub fn atomic(path: &Path, write: impl FnOnce(&mut File) -> Result<()>) -> Result<()> {
    let mut tmp = NamedTempFile::new_in(path.parent().ok_or("Некорректный путь")?)?;
    write(tmp.as_file_mut())?;
    tmp.as_file().sync_all()?;
    tmp.persist(path)?;
    Ok(())
}

const COLLECTION: &[u8; 8] = b"SPRX0005";

pub fn save(path: &Path, project: &Project) -> Result<()> {
    atomic(path, |file| {
        let mut out = BufWriter::new(file);
        if project.animations.len() == 1 && project.animations[0].name == FIRST_NAME {
            write_drawing(&mut out, project.doc())?;
        } else {
            out.write_all(COLLECTION)?;
            out.write_all(&[project.animations.len() as u8, project.active as u8])?;
            for animation in &project.animations {
                out.write_all(&[animation.name.len() as u8])?;
                out.write_all(animation.name.as_bytes())?;
                write_drawing(&mut out, &animation.drawing)?;
            }
        }
        out.flush()?;
        Ok(())
    })
}
fn write_drawing(out: &mut impl Write, doc: &Document) -> Result<()> {
    let animated =
        doc.range.is_some() || !doc.looping || doc.frames.iter().any(|f| f.duration_ms.is_some());
    let properties = animated || doc.layers.iter().any(|l| l.locked || l.opacity != 100);
    out.write_all(if animated {
        ANIMATED
    } else if properties {
        PROPERTIES
    } else {
        LAYERED
    })?;
    for value in [doc.w, doc.h, doc.frames.len()] {
        out.write_all(&(value as u16).to_le_bytes())?;
    }
    out.write_all(&[doc.fps])?;
    out.write_all(&[doc.layers.len() as u8])?;
    for layer in &doc.layers {
        out.write_all(&[u8::from(layer.visible)])?;
        out.write_all(&(layer.name.len() as u16).to_le_bytes())?;
        out.write_all(layer.name.as_bytes())?;
        if properties {
            out.write_all(&[u8::from(layer.locked), layer.opacity])?;
        }
    }
    if animated {
        let (start, end) = doc
            .range
            .map(|(a, b)| (a as u8 + 1, b as u8 + 1))
            .unwrap_or((0, 0));
        out.write_all(&[u8::from(doc.looping), start, end])?;
    }
    for frame in &doc.frames {
        if animated {
            out.write_all(&frame.duration_ms.unwrap_or(0).to_le_bytes())?;
        }
        for cel in &frame.cels {
            out.write_all(cel.as_flattened())?;
        }
    }
    Ok(())
}

pub fn load(path: &Path) -> Result<Project> {
    let mut reader = BufReader::new(File::open(path)?);
    let mut magic = [0; 8];
    reader.read_exact(&mut magic)?;
    let project = if &magic != COLLECTION {
        Project::from(read_drawing(&mut reader, magic, MAX_PIXELS)?)
    } else {
        let mut meta = [0; 2];
        reader.read_exact(&mut meta)?;
        let [count, active] = meta.map(usize::from);
        if !(1..=MAX_ANIMATIONS).contains(&count) || active >= count {
            return Err("Некорректный список анимаций".into());
        }
        let mut project = Project {
            animations: Vec::with_capacity(count),
            active,
        };
        let mut remaining = MAX_PIXELS;
        for _ in 0..count {
            let mut len = [0];
            reader.read_exact(&mut len)?;
            let mut bytes = vec![0; usize::from(len[0])];
            reader.read_exact(&mut bytes)?;
            let name = String::from_utf8(bytes)?;
            if !project.valid_name(&name, None) {
                return Err("Некорректное имя анимации".into());
            }
            reader.read_exact(&mut magic)?;
            let drawing = read_drawing(&mut reader, magic, remaining)?;
            if let Some(first) = project.animations.first() {
                if (first.drawing.w, first.drawing.h) != (drawing.w, drawing.h) {
                    return Err("Размеры холста анимаций различаются".into());
                }
            }
            remaining -= drawing.pixel_count();
            project.animations.push(Animation::new(name, drawing));
        }
        project
    };
    if reader.read(&mut [0])? != 0 {
        return Err("Лишние данные в проекте".into());
    }
    Ok(project)
}
fn read_drawing(reader: &mut impl Read, magic: [u8; 8], remaining: usize) -> Result<Document> {
    let mut header = [0; 15];
    header[..8].copy_from_slice(&magic);
    reader.read_exact(&mut header[8..])?;
    let legacy = &header[..8] == b"SPRX0001";
    let animated = &header[..8] == ANIMATED;
    let properties = animated || &header[..8] == PROPERTIES;
    if !legacy && !properties && &header[..8] != LAYERED {
        return Err("Неизвестный формат проекта".into());
    }
    let number = |i| u16::from_le_bytes([header[i], header[i + 1]]) as usize;
    let (w, h, count, fps) = (number(8), number(10), number(12), header[14]);
    if !(1..=MAX_SIDE).contains(&w)
        || !(1..=MAX_SIDE).contains(&h)
        || !(1..=MAX_FRAMES).contains(&count)
        || w * h * count > remaining
        || !(1..=60).contains(&fps)
    {
        return Err("Некорректные размеры проекта или скорость анимации".into());
    }
    let mut layers = vec![Layer::new(1)];
    if !legacy {
        let mut byte = [0];
        reader.read_exact(&mut byte)?;
        let n = byte[0] as usize;
        if !(1..=MAX_LAYERS).contains(&n) || w * h * count * n > remaining {
            return Err("Некорректное число слоёв".into());
        }
        layers.clear();
        for _ in 0..n {
            let mut meta = [0; 3];
            reader.read_exact(&mut meta)?;
            let len = u16::from_le_bytes([meta[1], meta[2]]) as usize;
            if len > 256 || meta[0] > 1 {
                return Err("Повреждены свойства слоя".into());
            }
            let mut name = vec![0; len];
            reader.read_exact(&mut name)?;
            let mut props = [0, 100];
            if properties {
                reader.read_exact(&mut props)?;
                if props[0] > 1 || props[1] > 100 {
                    return Err("Некорректные свойства слоя".into());
                }
            }
            layers.push(Layer {
                locked: props[0] != 0,
                opacity: props[1],
                name: String::from_utf8(name)?,
                visible: meta[0] != 0,
            });
        }
    }
    let (looping, range) = if animated {
        let mut timing = [0; 3];
        reader.read_exact(&mut timing)?;
        let [repeat, start, end] = timing;
        if repeat > 1 {
            return Err("Некорректный режим повтора".into());
        }
        let range = match (start, end) {
            (0, 0) => None,
            (a, b) if a > 0 && a <= b && b as usize <= count => {
                Some((usize::from(a) - 1, usize::from(b) - 1))
            }
            _ => return Err("Некорректный диапазон кадров".into()),
        };
        (repeat != 0, range)
    } else {
        (true, None)
    };
    let mut frames = Vec::with_capacity(count);
    for _ in 0..count {
        let duration_ms = if animated {
            let mut bytes = [0; 2];
            reader.read_exact(&mut bytes)?;
            match u16::from_le_bytes(bytes) {
                0 => None,
                ms @ 1..=MAX_DURATION_MS => Some(ms),
                _ => return Err("Некорректная длительность кадра".into()),
            }
        } else {
            None
        };
        let mut cels = Vec::with_capacity(layers.len());
        for _ in &layers {
            let mut pixels = vec![[0; 4]; w * h];
            reader.read_exact(pixels.as_flattened_mut())?;
            cels.push(Rc::new(pixels));
        }
        frames.push(Frame { cels, duration_ms });
    }
    Ok(Document {
        w,
        h,
        frames,
        layers,
        fps,
        range,
        looping,
    })
}

pub fn png(path: &Path) -> Result<Document> {
    let mut reader = ImageReader::with_format(BufReader::new(File::open(path)?), ImageFormat::Png);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_SIDE as u32);
    limits.max_image_height = Some(MAX_SIDE as u32);
    limits.max_alloc = Some(32 * 1024 * 1024);
    reader.limits(limits);
    let img = reader.decode()?.into_rgba8();
    let (w, h) = img.dimensions();
    Ok(Document {
        w: w as usize,
        h: h as usize,
        fps: 8,
        range: None,
        looping: true,
        layers: vec![Layer::new(1)],
        frames: vec![Frame::new(vec![Rc::new(
            img.pixels().map(|p| p.0).collect(),
        )])],
    })
}

pub fn export(path: &Path, doc: &Document, frames: &[Frame]) -> Result<()> {
    let mut img = RgbaImage::new((doc.w * frames.len()) as u32, doc.h as u32);
    for (index, frame) in frames.iter().enumerate() {
        for (y, row) in doc.composite(frame).chunks_exact(doc.w).enumerate() {
            let start = 4 * (y * doc.w * frames.len() + index * doc.w);
            img.as_mut()[start..start + doc.w * 4].copy_from_slice(row.as_flattened());
        }
    }
    atomic(path, |file| {
        img.write_to(file, ImageFormat::Png)?;
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn named_animations_keep_independent_layers_pixels_and_timing() {
        let mut project = Project::from(Document::blank(2, 1));
        project.animations[0].name = "Покой".into();
        let mut run = project.animations[0].clone();
        run.name = "Бег".into();
        project.animations.push(run);
        project.active = 1;
        let doc = project.doc_mut();
        doc.layers[0].name = "Контур".into();
        doc.fps = 16;
        doc.insert_frame(1, doc.empty_frame());
        doc.frames[1].duration_ms = Some(70);
        Rc::make_mut(&mut doc.frames[1].cels[0])[0] = [128, 16, 32, 255];
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("hero.sprx");
        save(&path, &project).unwrap();
        let loaded = load(&path).unwrap();
        assert_eq!(loaded.active, 1);
        assert_eq!(loaded.animations[1].name, "Бег");
        assert_eq!(loaded.doc().frames[1].duration_ms, Some(70));
        assert_eq!(loaded.doc().frames[1].cels[0][0], [128, 16, 32, 255]);
        let idle = &loaded.animations[0].drawing;
        assert_eq!(idle.frames.len(), 1);
        assert_eq!(idle.frames[0].cels[0][0], [0; 4]);
        assert_eq!(idle.fps, 8);
        assert_eq!(idle.layers[0].name, "Слой 1");
    }
    #[test]
    fn custom_timing_survives_save_with_layer_properties() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("animation.sprx");
        let mut doc = Document::blank(3, 2);
        doc.insert_frame(1, doc.empty_frame());
        doc.frames[1].duration_ms = Some(350);
        doc.layers[0].opacity = 75;
        doc.range = Some((1, 1));
        doc.looping = false;
        save(&path, &Project::from(doc.clone())).unwrap();
        let project = load(&path).unwrap();
        let loaded = project.doc();
        assert_eq!(loaded.frames[0].duration_ms, None);
        assert_eq!(loaded.frames[1].duration_ms, Some(350));
        assert_eq!(loaded.layers[0].opacity, 75);
        assert_eq!(loaded.range, doc.range);
        assert!(!loaded.looping);
    }
}
