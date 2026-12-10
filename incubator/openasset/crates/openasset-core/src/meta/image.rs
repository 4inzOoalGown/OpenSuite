use super::{Extracted, Src};
use image::{ImageDecoder, ImageFormat, ImageReader};
use serde_json::{json, Map, Value};
use std::io::{BufRead, BufReader, Seek};

fn expected(format: &str) -> ImageFormat {
    match format {
        "png" => ImageFormat::Png,
        "jpeg" => ImageFormat::Jpeg,
        "webp" => ImageFormat::WebP,
        _ => ImageFormat::Tiff,
    }
}

pub fn format_name(f: ImageFormat) -> &'static str {
    match f {
        ImageFormat::Png => "png",
        ImageFormat::Jpeg => "jpeg",
        ImageFormat::WebP => "webp",
        ImageFormat::Tiff => "tiff",
        ImageFormat::Gif => "gif",
        ImageFormat::Bmp => "bmp",
        _ => "other",
    }
}

fn header<R: BufRead + Seek>(
    format: &str,
    r: R,
) -> Result<(u32, u32, String, ImageFormat), String> {
    let reader = ImageReader::new(r)
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    let actual = reader
        .format()
        .ok_or_else(|| format!("content is not a recognised image (expected {format})"))?;
    let reader = if matches!(
        actual,
        ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::WebP | ImageFormat::Tiff
    ) {
        reader
    } else {
        return Err(format!(
            "content is {} but only PNG, JPEG, WebP and TIFF are read",
            format_name(actual)
        ));
    };
    let dec = reader.into_decoder().map_err(|e| e.to_string())?;
    let (w, h) = dec.dimensions();
    if w == 0 || h == 0 {
        return Err("image has zero width or height".into());
    }
    Ok((w, h, format!("{:?}", dec.color_type()), actual))
}

const EXIF_TAGS: &[(exif::Tag, &str)] = &[
    (exif::Tag::Make, "Make"),
    (exif::Tag::Model, "Model"),
    (exif::Tag::DateTimeOriginal, "DateTimeOriginal"),
    (exif::Tag::DateTime, "DateTime"),
    (exif::Tag::Orientation, "Orientation"),
    (exif::Tag::ExposureTime, "ExposureTime"),
    (exif::Tag::FNumber, "FNumber"),
    (exif::Tag::PhotographicSensitivity, "ISO"),
    (exif::Tag::FocalLength, "FocalLength"),
    (exif::Tag::LensModel, "LensModel"),
    (exif::Tag::Software, "Software"),
    (exif::Tag::Artist, "Artist"),
    (exif::Tag::Copyright, "Copyright"),
    (exif::Tag::ImageDescription, "ImageDescription"),
];

fn exif_fields<R: BufRead + Seek>(mut r: R) -> Option<Map<String, Value>> {
    let ex = exif::Reader::new().read_from_container(&mut r).ok()?;
    let mut m = Map::new();
    for (tag, name) in EXIF_TAGS {
        if let Some(f) = ex.get_field(*tag, exif::In::PRIMARY) {
            let v = f.display_value().with_unit(&ex).to_string();
            let v = v.trim_matches('"').trim().to_string();
            if !v.is_empty() {
                m.insert((*name).into(), Value::String(v));
            }
        }
    }
    if ex
        .get_field(exif::Tag::GPSLatitude, exif::In::PRIMARY)
        .is_some()
    {
        m.insert("GPS".into(), Value::String("present".into()));
    }
    Some(m)
}

pub fn extract(format: &str, src: &Src) -> Result<Extracted, String> {
    let (w, h, color, actual, exif) = match src {
        Src::Mem(_) => {
            let c = src.cursor().ok_or("no data")?;
            let (w, h, color, actual) = header(format, c)?;
            let exif = exif_fields(src.cursor().ok_or("no data")?);
            (w, h, color, actual, exif)
        }
        Src::File(p) => {
            let open = || {
                std::fs::File::open(p)
                    .map(BufReader::new)
                    .map_err(|e| e.to_string())
            };
            let (w, h, color, actual) = header(format, open()?)?;
            let exif = exif_fields(open()?);
            (w, h, color, actual, exif)
        }
    };
    let mut x = Extracted {
        width: Some(w),
        height: Some(h),
        ..Default::default()
    };
    x.meta.insert("color".into(), json!(color));
    if actual != expected(format) {
        x.meta
            .insert("content_format".into(), json!(format_name(actual)));
    }
    if let Some(e) = exif.filter(|e| !e.is_empty()) {
        for k in [
            "Make",
            "Model",
            "LensModel",
            "Artist",
            "Software",
            "ImageDescription",
        ] {
            if let Some(Value::String(v)) = e.get(k) {
                x.fields.push(v.clone());
            }
        }
        x.meta.insert("exif".into(), Value::Object(e));
    }
    Ok(x)
}
