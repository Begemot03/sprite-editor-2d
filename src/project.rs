use crate::document::*;
use std::rc::Rc;

pub const MAX_ANIMATIONS: usize = 128;
pub const FIRST_NAME: &str = "Анимация 1";

#[derive(Clone)]
pub struct Animation {
    pub name: String,
    pub drawing: Rc<Document>,
    pub frame: usize,
    pub layer: usize,
}
impl Animation {
    pub fn new(name: String, drawing: Document) -> Self {
        Self {
            name,
            drawing: Rc::new(drawing),
            frame: 0,
            layer: 0,
        }
    }
}
#[derive(Clone)]
pub struct Project {
    pub animations: Vec<Animation>,
    pub active: usize,
}
impl From<Document> for Project {
    fn from(doc: Document) -> Self {
        Self {
            animations: vec![Animation::new(FIRST_NAME.to_owned(), doc)],
            active: 0,
        }
    }
}
impl Project {
    pub fn doc(&self) -> &Document {
        &self.animations[self.active].drawing
    }
    pub fn doc_mut(&mut self) -> &mut Document {
        Rc::make_mut(&mut self.animations[self.active].drawing)
    }
    pub fn fits(&self, frames: usize, layers: usize) -> bool {
        let doc = self.doc();
        doc.fits(frames, layers)
            && self.pixel_count() - doc.pixel_count() + doc.w * doc.h * frames * layers
                <= MAX_PIXELS
    }
    pub fn pixel_count(&self) -> usize {
        self.animations
            .iter()
            .map(|a| a.drawing.pixel_count())
            .sum()
    }
    pub fn valid_name(&self, name: &str, except: Option<usize>) -> bool {
        !name.trim().is_empty()
            && name.len() <= 192
            && !name.chars().any(char::is_control)
            && self
                .animations
                .iter()
                .enumerate()
                .all(|(i, a)| Some(i) == except || a.name != name)
    }
}
