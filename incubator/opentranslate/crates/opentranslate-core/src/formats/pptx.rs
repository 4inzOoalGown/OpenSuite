use super::package::{split_bom, Package};
use super::runs::{self, Item, Items, Runs};
use super::{Doc, Format, Target};
use crate::xml::{self, Kind, Ns};
use crate::{Error, Result};

const F: &str = "pptx";

fn items(bytes: &[u8]) -> Result<Items> {
    let mut p = Package::open(bytes, F)?;
    let main = p.main_part()?;
    let pres = p.need(&main)?;
    let mut ids = Vec::new();
    let mut root = false;
    xml::walk(F, split_bom(&pres).1, &mut |e| {
        if matches!(e.kind, Kind::Start | Kind::Empty) && e.ns == Ns::Slide {
            root |= e.depth == 0 && e.local == "presentation";
            if e.local == "sldId" && e.depth == 2 {
                ids.extend(e.rel_id());
            }
        }
        Ok(())
    })?;
    if !root {
        return Err(Error::bad_file(F, "this is not a presentation"));
    }
    let rels = p.rels(&main)?;
    let mut out = Items {
        parts: Vec::new(),
        items: Vec::new(),
    };
    for (i, id) in ids.iter().enumerate() {
        let slide = rels
            .iter()
            .find(|r| &r.id == id && r.kind == "slide")
            .ok_or_else(|| Error::bad_file(F, format!("slide {} is missing", i + 1)))?;
        let notes = p
            .rels(&slide.target)?
            .into_iter()
            .find(|r| r.kind == "notesSlide")
            .map(|r| (r.target, format!("slide {} notes", i + 1)));
        let parts = std::iter::once((slide.target.clone(), format!("slide {}", i + 1)));
        for (name, context) in parts.chain(notes) {
            if out.parts.iter().any(|x| x.0 == name) {
                continue;
            }
            let full = p.need(&name)?;
            let s = split_bom(&full).1;
            let mut runs = Runs::new(Ns::Drawing, "p");
            let part = out.parts.len();
            let list = &mut out.items;
            xml::walk(F, s, &mut |e| {
                if let Some(para) = runs.event(e, s).filter(|x| x.translatable()) {
                    list.push(Item {
                        part,
                        para,
                        context: context.clone(),
                    });
                }
                Ok(())
            })?;
            out.parts.push((name, full));
        }
    }
    Ok(out)
}

pub fn extract(bytes: &[u8]) -> Result<Doc> {
    runs::extract(Format::Pptx, items(bytes)?)
}

pub fn rebuild(bytes: &[u8], targets: &[Option<Target>]) -> Result<Vec<u8>> {
    runs::rebuild(bytes, &items(bytes)?, targets, F, false)
}
