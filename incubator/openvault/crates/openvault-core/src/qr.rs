use crate::totp::Totp;
use crate::{Error, Result};
use image::{ColorType, GenericImage, GenericImageView, ImageDecoder, ImageFormat, Luma};
use std::cell::Cell;
use std::io::Cursor;
use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};
use std::time::{Duration, Instant};
use zeroize::Zeroizing;

pub const MAX_IMAGE: usize = 10 * 1024 * 1024;
pub const MAX_SIDE: u32 = 10_000;
pub const MAX_PIXELS: u64 = 24_000_000;
const MAX_ALLOC: u64 = 256 * 1024 * 1024;
const MAX_TEXT: usize = 8192;
const MAX_FINDERS: u32 = 200;
const TIME_LIMIT: Duration = Duration::from_secs(10);

// rqrr region colours
const TMP: u8 = 4;
const FINDER: u8 = 2;

fn unreadable() -> Error {
    Error::new("image_unreadable", "the image cannot be read")
}

fn dimensions() -> Error {
    Error::new("image_dimensions", "the image has too many pixels")
        .with("side", MAX_SIDE)
        .with("mp", MAX_PIXELS / 1_000_000)
}

// Grey image with a work budget
struct Gray {
    w: u32,
    h: u32,
    px: Zeroizing<Vec<u8>>,
    end: Instant,
    reads: Cell<u32>,
    finders: u32,
    last: u8,
}

impl Gray {
    fn check_time(&self) {
        if Instant::now() > self.end {
            resume_unwind(Box::new(()));
        }
    }
    fn count(&self) {
        let n = self.reads.get().wrapping_add(1);
        self.reads.set(n);
        if n & 0xf_ffff == 0 {
            self.check_time();
        }
    }
    fn at(&self, x: u32, y: u32) -> usize {
        assert!(x < self.w && y < self.h);
        y as usize * self.w as usize + x as usize
    }
}

impl Clone for Gray {
    fn clone(&self) -> Gray {
        self.check_time();
        Gray {
            w: self.w,
            h: self.h,
            px: self.px.clone(),
            end: self.end,
            reads: self.reads.clone(),
            finders: self.finders,
            last: self.last,
        }
    }
}

impl GenericImageView for Gray {
    type Pixel = Luma<u8>;
    fn dimensions(&self) -> (u32, u32) {
        self.count();
        (self.w, self.h)
    }
    fn get_pixel(&self, x: u32, y: u32) -> Luma<u8> {
        self.count();
        Luma([self.px[self.at(x, y)]])
    }
}

impl GenericImage for Gray {
    fn get_pixel_mut(&mut self, _: u32, _: u32) -> &mut Luma<u8> {
        unimplemented!()
    }
    fn put_pixel(&mut self, x: u32, y: u32, p: Luma<u8>) {
        let v = p.0[0];
        if self.last == TMP && v == FINDER {
            self.finders += 1;
            if self.finders > MAX_FINDERS {
                resume_unwind(Box::new(()));
            }
        }
        self.last = v;
        let i = self.at(x, y);
        self.px[i] = v;
    }
    fn blend_pixel(&mut self, x: u32, y: u32, p: Luma<u8>) {
        self.put_pixel(x, y, p);
    }
}

pub fn from_base64(s: &str) -> Result<Zeroizing<Vec<u8>>> {
    if s.len() > MAX_IMAGE.div_ceil(3) * 4 {
        return Err(
            Error::new("too_large", "the file is too large").with("max", MAX_IMAGE / (1024 * 1024))
        );
    }
    data_encoding::BASE64
        .decode(s.as_bytes())
        .map(Zeroizing::new)
        .map_err(|_| unreadable())
}

fn format_of(b: &[u8]) -> Result<ImageFormat> {
    if b.starts_with(b"\x89PNG\r\n\x1a\n") {
        Ok(ImageFormat::Png)
    } else if b.starts_with(b"\xff\xd8\xff") {
        Ok(ImageFormat::Jpeg)
    } else {
        Err(Error::new("image_format", "not a PNG or JPEG image"))
    }
}

// Luminance of one pixel on white
fn luma(px: &[u8], channels: usize, wide: bool) -> u8 {
    let c = |i: usize| u32::from(px[if wide { i * 2 } else { i }]);
    let v = if channels >= 3 {
        (c(0) * 299 + c(1) * 587 + c(2) * 114) / 1000
    } else {
        c(0)
    };
    let a = if channels.is_multiple_of(2) {
        c(channels - 1)
    } else {
        255
    };
    ((v * a + 255 * (255 - a)) / 255) as u8
}

fn decode(bytes: &[u8]) -> Result<Gray> {
    let mut rd = image::ImageReader::with_format(Cursor::new(bytes), format_of(bytes)?);
    let mut lim = image::Limits::default();
    lim.max_image_width = Some(MAX_SIDE);
    lim.max_image_height = Some(MAX_SIDE);
    lim.max_alloc = Some(MAX_ALLOC);
    rd.limits(lim);
    let dec = rd.into_decoder().map_err(|e| match e {
        image::ImageError::Limits(_) => dimensions(),
        _ => unreadable(),
    })?;
    let (w, h) = dec.dimensions();
    if w > MAX_SIDE || h > MAX_SIDE || u64::from(w) * u64::from(h) > MAX_PIXELS {
        return Err(dimensions());
    }
    if w == 0 || h == 0 {
        return Err(unreadable());
    }
    let color = dec.color_type();
    let wide = match color {
        ColorType::L8 | ColorType::La8 | ColorType::Rgb8 | ColorType::Rgba8 => false,
        ColorType::L16 | ColorType::La16 | ColorType::Rgb16 | ColorType::Rgba16 => true,
        _ => return Err(unreadable()),
    };
    let size = usize::try_from(dec.total_bytes()).map_err(|_| dimensions())?;
    let mut raw = Zeroizing::new(vec![0u8; size]);
    dec.read_image(&mut raw).map_err(|_| unreadable())?;
    let channels = usize::from(color.channel_count());
    let mut px = Zeroizing::new(Vec::with_capacity(w as usize * h as usize));
    if wide {
        let high = usize::from(cfg!(target_endian = "little"));
        px.extend(
            raw.chunks_exact(channels * 2)
                .map(|p| luma(&p[high..], channels, true)),
        );
    } else {
        px.extend(raw.chunks_exact(channels).map(|p| luma(p, channels, false)));
    }
    if px.len() != w as usize * h as usize {
        return Err(unreadable());
    }
    Ok(Gray {
        w,
        h,
        px,
        end: Instant::now() + TIME_LIMIT,
        reads: Cell::new(0),
        finders: 0,
        last: 0,
    })
}

fn codes(bytes: &[u8]) -> Result<Vec<Zeroizing<Vec<u8>>>> {
    let mut img = rqrr::PreparedImage::prepare(decode(bytes)?);
    let mut out: Vec<Zeroizing<Vec<u8>>> = Vec::new();
    for g in img.detect_grids() {
        let mut text = Zeroizing::new(Vec::with_capacity(MAX_TEXT));
        if g.decode_to(&mut *text).is_ok() && !out.contains(&text) {
            out.push(text);
        }
    }
    Ok(out)
}

fn starts(text: &str, prefix: &str) -> bool {
    text.get(..prefix.len())
        .is_some_and(|s| s.eq_ignore_ascii_case(prefix))
}

pub fn read_totp(bytes: &[u8]) -> Result<Totp> {
    let found =
        catch_unwind(AssertUnwindSafe(|| codes(bytes))).unwrap_or_else(|_| Err(unreadable()))?;
    if found.len() > 1 {
        return Err(
            Error::new("qr_several", "the image has several QR codes").with("n", found.len())
        );
    }
    let Some(code) = found.first() else {
        return Err(Error::new("qr_none", "no readable QR code in the image"));
    };
    let text = std::str::from_utf8(code).unwrap_or("").trim();
    if starts(text, "otpauth-migration:") {
        return Err(Error::new(
            "qr_migration",
            "the QR code is an export of an authenticator app",
        ));
    }
    if !starts(text, "otpauth://totp/") && !starts(text, "otpauth://hotp") {
        return Err(Error::new("qr_not_totp", "the QR code has no TOTP secret"));
    }
    Totp::parse(text)
}
