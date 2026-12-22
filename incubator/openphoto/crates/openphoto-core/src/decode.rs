use crate::color::srgb_decode;
use crate::img::Img;
use crate::{Error, Result};
use std::path::Path;
use std::sync::OnceLock;

pub const RASTER: [&str; 5] = ["jpg", "jpeg", "png", "tif", "tiff"];
pub const RAW: [&str; 21] = [
    "dng", "cr2", "cr3", "crw", "nef", "nrw", "arw", "srw", "raf", "orf", "rw2", "pef", "erf",
    "mef", "mos", "kdc", "dcr", "dcs", "iiq", "3fr", "mrw",
];

pub fn ext(path: &Path) -> String {
    path.extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}

pub fn is_raw(path: &Path) -> bool {
    RAW.contains(&ext(path).as_str())
}

pub fn supported(path: &Path) -> bool {
    let e = ext(path);
    RASTER.contains(&e.as_str()) || (cfg!(feature = "raw") && RAW.contains(&e.as_str()))
}

fn lut8() -> &'static [f32; 256] {
    static L: OnceLock<[f32; 256]> = OnceLock::new();
    L.get_or_init(|| std::array::from_fn(|i| srgb_decode(i as f32 / 255.0)))
}

fn lut16() -> &'static Vec<f32> {
    static L: OnceLock<Vec<f32>> = OnceLock::new();
    L.get_or_init(|| {
        (0..65536)
            .map(|i| srgb_decode(i as f32 / 65535.0))
            .collect()
    })
}

pub struct Decoded {
    pub img: Img,
    pub raw: bool,
    pub bits: u8,
}

fn decode_err(path: &Path, msg: impl std::fmt::Display) -> Error {
    Error::new("decode_failed", format!("{}: {msg}", path.display()))
        .with("path", path.display().to_string())
        .with("detail", msg.to_string())
}

pub fn decode(path: &Path) -> Result<Decoded> {
    if !path.is_file() {
        return Err(
            Error::new("missing_original", format!("{} is missing", path.display()))
                .with("path", path.display().to_string()),
        );
    }
    if is_raw(path) {
        return decode_raw(path);
    }
    decode_raster(path)
}

fn decode_raster(path: &Path) -> Result<Decoded> {
    use image::{DynamicImage, ImageDecoder, ImageReader};
    let reader = ImageReader::open(path)
        .map_err(|e| Error::io(path, &e))?
        .with_guessed_format()
        .map_err(|e| Error::io(path, &e))?;
    let mut dec = reader.into_decoder().map_err(|e| decode_err(path, e))?;
    let orientation = dec
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut d = DynamicImage::from_decoder(dec).map_err(|e| decode_err(path, e))?;
    d.apply_orientation(orientation);
    let (w, h) = (d.width() as usize, d.height() as usize);
    let sixteen = matches!(
        d,
        DynamicImage::ImageLuma16(_)
            | DynamicImage::ImageLumaA16(_)
            | DynamicImage::ImageRgb16(_)
            | DynamicImage::ImageRgba16(_)
    );
    let data: Vec<f32> = if sixteen {
        let l = lut16();
        d.into_rgb16()
            .into_raw()
            .iter()
            .map(|v| l[*v as usize])
            .collect()
    } else if matches!(
        d,
        DynamicImage::ImageRgb32F(_) | DynamicImage::ImageRgba32F(_)
    ) {
        d.into_rgb32f().into_raw()
    } else {
        let l = lut8();
        d.into_rgb8()
            .into_raw()
            .iter()
            .map(|v| l[*v as usize])
            .collect()
    };
    Ok(Decoded {
        img: Img { w, h, data },
        raw: false,
        bits: if sixteen { 16 } else { 8 },
    })
}

pub fn orient(img: Img, exif: u16) -> Img {
    let (w, h) = (img.w, img.h);
    let swap = matches!(exif, 5..=8);
    let (nw, nh) = if swap { (h, w) } else { (w, h) };
    if exif <= 1 || exif > 8 {
        return img;
    }
    Img::from_fn(nw, nh, |x, y| {
        let (sx, sy) = match exif {
            2 => (w - 1 - x, y),
            3 => (w - 1 - x, h - 1 - y),
            4 => (x, h - 1 - y),
            5 => (y, x),
            6 => (y, h - 1 - x),
            7 => (w - 1 - y, h - 1 - x),
            _ => (w - 1 - y, x),
        };
        img.px(sx, sy)
    })
}

#[cfg(feature = "raw")]
fn decode_raw(path: &Path) -> Result<Decoded> {
    use rawler::imgop::develop::{Intermediate, ProcessingStep, RawDevelop};
    let p = path.to_path_buf();
    let res = std::panic::catch_unwind(move || -> std::result::Result<(Img, u16), String> {
        let raw = rawler::decode_file(&p).map_err(|e| e.to_string())?;
        let orientation = raw.orientation.to_u16();
        let dev = RawDevelop::new_with(&[
            ProcessingStep::Rescale,
            ProcessingStep::Demosaic,
            ProcessingStep::FujiRotate,
            ProcessingStep::CropActiveArea,
            ProcessingStep::WhiteBalance,
            ProcessingStep::Calibrate,
            ProcessingStep::CropDefault,
        ]);
        let img = match dev.develop_intermediate(&raw).map_err(|e| e.to_string())? {
            Intermediate::ThreeColor(px) => Img {
                w: px.width,
                h: px.height,
                data: px.data.iter().flat_map(|p| *p).collect(),
            },
            Intermediate::Monochrome(px) => Img {
                w: px.width,
                h: px.height,
                data: px.data.iter().flat_map(|v| [*v, *v, *v]).collect(),
            },
            Intermediate::FourColor(_) => return Err("four-colour output is not supported".into()),
        };
        Ok((img, orientation))
    });
    match res {
        Ok(Ok((img, o))) => Ok(Decoded {
            img: orient(img, o),
            raw: true,
            bits: 16,
        }),
        Ok(Err(e)) => Err(decode_err(path, e)),
        Err(_) => Err(decode_err(path, "the RAW decoder stopped on this file")),
    }
}

#[cfg(not(feature = "raw"))]
fn decode_raw(path: &Path) -> Result<Decoded> {
    Err(Error::new("raw_disabled", "this build has no RAW support")
        .with("path", path.display().to_string()))
}

pub fn raw_decoder() -> Option<&'static str> {
    if cfg!(feature = "raw") {
        Some("rawler 0.8 (LGPL-2.1)")
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orientation_6_rotates_clockwise() {
        let i = Img::from_fn(3, 2, |x, y| [x as f32, y as f32, 0.0]);
        let o = orient(i.clone(), 6);
        assert_eq!((o.w, o.h), (2, 3));
        assert_eq!(o.px(0, 0), i.px(0, 1));
        assert_eq!(o.px(1, 0), i.px(0, 0));
        let o = orient(i.clone(), 8);
        assert_eq!(o.px(0, 0), i.px(2, 0));
        assert_eq!(orient(orient(i.clone(), 3), 3), i);
    }
}
