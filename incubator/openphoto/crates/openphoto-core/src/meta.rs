use serde::Serialize;
use std::path::Path;

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct Exif {
    pub make: Option<String>,
    pub model: Option<String>,
    pub lens: Option<String>,
    pub captured: Option<String>,
    pub exposure: Option<String>,
    pub fnumber: Option<f64>,
    pub iso: Option<u32>,
    pub focal: Option<f64>,
    pub gps_lat: Option<f64>,
    pub gps_lon: Option<f64>,
    pub artist: Option<String>,
    pub copyright: Option<String>,
    pub description: Option<String>,
    pub orientation: Option<u32>,
    pub fields: Vec<(String, String)>,
}

fn text(f: &exif::Field) -> Option<String> {
    match &f.value {
        exif::Value::Ascii(v) => {
            let s: String = v
                .iter()
                .map(|b| {
                    String::from_utf8_lossy(b)
                        .trim_matches(char::from(0))
                        .trim()
                        .to_string()
                })
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" ");
            (!s.is_empty()).then_some(s)
        }
        _ => {
            let s = f.display_value().to_string();
            (!s.is_empty()).then_some(s)
        }
    }
}

fn rational(f: &exif::Field) -> Option<f64> {
    match &f.value {
        exif::Value::Rational(v) => v.first().map(|r| r.to_f64()),
        exif::Value::SRational(v) => v.first().map(|r| r.to_f64()),
        _ => f.value.get_uint(0).map(|v| v as f64),
    }
}

fn gps(ex: &exif::Exif, tag: exif::Tag, rtag: exif::Tag) -> Option<f64> {
    let f = ex.get_field(tag, exif::In::PRIMARY)?;
    let v = match &f.value {
        exif::Value::Rational(v) if v.len() >= 3 => {
            v[0].to_f64() + v[1].to_f64() / 60.0 + v[2].to_f64() / 3600.0
        }
        _ => return None,
    };
    let r = ex
        .get_field(rtag, exif::In::PRIMARY)
        .and_then(text)
        .unwrap_or_default();
    Some(if r.starts_with('S') || r.starts_with('W') {
        -v
    } else {
        v
    })
}

pub fn read(path: &Path) -> Option<Exif> {
    let file = std::fs::File::open(path).ok()?;
    let mut r = std::io::BufReader::new(file);
    let ex = exif::Reader::new().read_from_container(&mut r).ok()?;
    let get = |t: exif::Tag| ex.get_field(t, exif::In::PRIMARY);
    use exif::Tag;
    let exposure = get(Tag::ExposureTime).and_then(|f| match &f.value {
        exif::Value::Rational(v) => v.first().map(|r| {
            if r.num == 0 || r.denom == 0 {
                "0".to_string()
            } else if r.to_f64() < 1.0 {
                format!("1/{}", (r.denom as f64 / r.num as f64).round())
            } else {
                format!("{}", r.to_f64())
            }
        }),
        _ => None,
    });
    let mut fields: Vec<(String, String)> = ex
        .fields()
        .filter(|f| f.ifd_num == exif::In::PRIMARY)
        .filter(|f| !matches!(f.tag, Tag::MakerNote | Tag::UserComment) && f.tag.number() < 0xc000)
        .map(|f| {
            (
                f.tag.to_string(),
                f.display_value().with_unit(&ex).to_string(),
            )
        })
        .filter(|(_, v)| v.len() < 200)
        .collect();
    fields.sort();
    fields.dedup_by(|a, b| a.0 == b.0);
    Some(Exif {
        make: get(Tag::Make).and_then(text),
        model: get(Tag::Model).and_then(text),
        lens: get(Tag::LensModel).and_then(text),
        captured: get(Tag::DateTimeOriginal)
            .or_else(|| get(Tag::DateTime))
            .and_then(|f| match &f.value {
                exif::Value::Ascii(v) => v.first().and_then(|b| exif::DateTime::from_ascii(b).ok()),
                _ => None,
            })
            .map(|d| {
                format!(
                    "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
                    d.year, d.month, d.day, d.hour, d.minute, d.second
                )
            }),
        exposure,
        fnumber: get(Tag::FNumber).and_then(rational),
        iso: get(Tag::PhotographicSensitivity).and_then(|f| f.value.get_uint(0)),
        focal: get(Tag::FocalLength).and_then(rational),
        gps_lat: gps(&ex, Tag::GPSLatitude, Tag::GPSLatitudeRef),
        gps_lon: gps(&ex, Tag::GPSLongitude, Tag::GPSLongitudeRef),
        artist: get(Tag::Artist).and_then(text),
        copyright: get(Tag::Copyright).and_then(text),
        description: get(Tag::ImageDescription).and_then(text),
        orientation: get(Tag::Orientation).and_then(|f| f.value.get_uint(0)),
        fields,
    })
}

pub struct ExifOut<'a> {
    pub make: Option<&'a str>,
    pub model: Option<&'a str>,
    pub lens: Option<&'a str>,
    pub captured: Option<&'a str>,
    pub artist: Option<&'a str>,
    pub copyright: Option<&'a str>,
    pub description: Option<&'a str>,
    pub gps: Option<(f64, f64)>,
    pub software: &'a str,
}

fn dms(v: f64) -> Vec<exif::Rational> {
    let v = v.abs();
    let d = v.floor();
    let m = ((v - d) * 60.0).floor();
    let s = ((v - d) * 60.0 - m) * 60.0;
    vec![
        exif::Rational {
            num: d as u32,
            denom: 1,
        },
        exif::Rational {
            num: m as u32,
            denom: 1,
        },
        exif::Rational {
            num: (s * 1000.0).round() as u32,
            denom: 1000,
        },
    ]
}

pub fn build_exif(o: &ExifOut) -> Option<Vec<u8>> {
    use exif::{Field, In, Tag, Value};
    let ascii = |t: Tag, s: &str, ifd: In| Field {
        tag: t,
        ifd_num: ifd,
        value: Value::Ascii(vec![s.as_bytes().to_vec()]),
    };
    let mut fields: Vec<Field> = Vec::new();
    let p = In::PRIMARY;
    for (t, v) in [
        (Tag::Make, o.make),
        (Tag::Model, o.model),
        (Tag::Artist, o.artist),
        (Tag::Copyright, o.copyright),
        (Tag::ImageDescription, o.description),
        (Tag::LensModel, o.lens),
        (Tag::Software, Some(o.software)),
    ] {
        if let Some(v) = v.filter(|v| !v.is_empty()) {
            fields.push(ascii(t, v, p));
        }
    }
    if let Some(c) = o.captured {
        let s = c.replacen('-', ":", 2).replace('T', " ");
        fields.push(ascii(Tag::DateTimeOriginal, &s, p));
    }
    fields.push(Field {
        tag: Tag::Orientation,
        ifd_num: p,
        value: Value::Short(vec![1]),
    });
    if let Some((lat, lon)) = o.gps {
        fields.push(Field {
            tag: Tag::GPSVersionID,
            ifd_num: p,
            value: Value::Byte(vec![2, 3, 0, 0]),
        });
        fields.push(ascii(
            Tag::GPSLatitudeRef,
            if lat < 0.0 { "S" } else { "N" },
            p,
        ));
        fields.push(Field {
            tag: Tag::GPSLatitude,
            ifd_num: p,
            value: Value::Rational(dms(lat)),
        });
        fields.push(ascii(
            Tag::GPSLongitudeRef,
            if lon < 0.0 { "W" } else { "E" },
            p,
        ));
        fields.push(Field {
            tag: Tag::GPSLongitude,
            ifd_num: p,
            value: Value::Rational(dms(lon)),
        });
    }
    let mut w = exif::experimental::Writer::new();
    for f in &fields {
        w.push_field(f);
    }
    let mut buf = std::io::Cursor::new(Vec::new());
    w.write(&mut buf, false).ok()?;
    Some(buf.into_inner())
}
