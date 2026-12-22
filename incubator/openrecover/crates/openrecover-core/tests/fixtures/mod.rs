#![allow(dead_code)]

use openrecover_core::output::FreeSpace;
use openrecover_core::{recover, Kind, Options, Report};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    pub fn bytes(&mut self, n: usize) -> Vec<u8> {
        (0..n).map(|_| self.next() as u8).collect()
    }
}

fn be16(v: usize) -> [u8; 2] {
    (v as u16).to_be_bytes()
}

pub fn jpeg_with(rng: &mut Rng, scan: usize, thumb: Option<&[u8]>) -> Vec<u8> {
    let mut j = vec![0xFF, 0xD8];
    j.extend([0xFF, 0xE0, 0, 16]);
    j.extend(b"JFIF\0\x01\x01\0\0\x01\0\x01\0\0");
    if let Some(t) = thumb {
        j.extend([0xFF, 0xE1]);
        j.extend(be16(2 + 6 + t.len()));
        j.extend(b"Exif\0\0");
        j.extend(t);
    }
    j.extend([0xFF, 0xDB, 0, 67, 0]);
    j.extend((1..=64).map(|i| i as u8));
    j.extend([
        0xFF, 0xC0, 0, 17, 8, 0, 64, 0, 64, 3, 1, 0x22, 0, 2, 0x11, 1, 3, 0x11, 1,
    ]);
    j.extend([0xFF, 0xC4, 0, 20, 0x00, 0, 1]);
    j.extend([0; 14]);
    j.push(0);
    j.extend([0xFF, 0xDA, 0, 12, 3, 1, 0, 2, 0x11, 3, 0x11, 0, 63, 0]);
    let mut n = 0;
    for b in rng.bytes(scan) {
        j.push(b);
        if b == 0xFF {
            j.push(0);
        }
        n += 1;
        if n % 4096 == 0 {
            j.extend([0xFF, 0xD0 + ((n / 4096) % 8) as u8]);
        }
    }
    j.extend([0xFF, 0xD9]);
    j
}

pub fn jpeg(rng: &mut Rng, scan: usize) -> Vec<u8> {
    jpeg_with(rng, scan, None)
}

fn png_chunk(out: &mut Vec<u8>, ty: &[u8; 4], data: &[u8]) {
    out.extend((data.len() as u32).to_be_bytes());
    let mut c = crc32fast::Hasher::new();
    c.update(ty);
    c.update(data);
    out.extend(ty);
    out.extend(data);
    out.extend(c.finalize().to_be_bytes());
}

pub fn png(rng: &mut Rng, idat: usize) -> Vec<u8> {
    let mut p = b"\x89PNG\r\n\x1a\n".to_vec();
    png_chunk(&mut p, b"IHDR", &[0, 0, 0, 32, 0, 0, 0, 32, 8, 2, 0, 0, 0]);
    png_chunk(&mut p, b"tEXt", b"Comment\0fixture");
    for part in rng.bytes(idat).chunks(8192) {
        png_chunk(&mut p, b"IDAT", part);
    }
    png_chunk(&mut p, b"IEND", &[]);
    p
}

pub fn gif(rng: &mut Rng, data: usize) -> Vec<u8> {
    let mut g = b"GIF89a".to_vec();
    g.extend([16, 0, 16, 0, 0x80, 0, 0]);
    g.extend([0, 0, 0, 255, 255, 255]);
    g.extend([0x21, 0xF9, 4, 0, 0, 0, 0, 0]);
    g.extend([0x2C, 0, 0, 0, 0, 16, 0, 16, 0, 0, 2]);
    for part in rng.bytes(data).chunks(255) {
        g.push(part.len() as u8);
        g.extend(part);
    }
    g.extend([0, 0x3B]);
    g
}

pub fn pdf(rng: &mut Rng, stream: usize) -> Vec<u8> {
    let mut p = b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let o1 = p.len();
    p.extend(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");
    let o2 = p.len();
    p.extend(b"2 0 obj\n<< /Type /Pages /Kids [] /Count 0 >>\nendobj\n");
    let o3 = p.len();
    p.extend(format!("3 0 obj\n<< /Length {stream} >>\nstream\n").as_bytes());
    p.extend(
        rng.bytes(stream)
            .into_iter()
            .map(|b| if b == b'%' { b'#' } else { b }),
    );
    p.extend(b"\nendstream\nendobj\n");
    let x = p.len();
    p.extend(b"xref\n0 4\n0000000000 65535 f \n");
    for o in [o1, o2, o3] {
        p.extend(format!("{o:010} 00000 n \n").as_bytes());
    }
    p.extend(format!("trailer\n<< /Size 4 /Root 1 0 R >>\nstartxref\n{x}\n%%EOF\n").as_bytes());
    p
}

pub fn zip(rng: &mut Rng, sizes: &[usize]) -> Vec<u8> {
    let mut z = vec![];
    let mut central = vec![];
    for (i, &n) in sizes.iter().enumerate() {
        let name = format!("file{i}.bin");
        let body = rng.bytes(n);
        let crc = crc32fast::hash(&body);
        let off = z.len() as u32;
        let mut h = vec![];
        h.extend(b"PK\x03\x04");
        h.extend(20u16.to_le_bytes());
        h.extend(0u16.to_le_bytes());
        h.extend(0u16.to_le_bytes());
        h.extend([0, 0, 0x21, 0x5A]);
        h.extend(crc.to_le_bytes());
        h.extend((n as u32).to_le_bytes());
        h.extend((n as u32).to_le_bytes());
        h.extend((name.len() as u16).to_le_bytes());
        h.extend(0u16.to_le_bytes());
        z.extend(&h);
        z.extend(name.as_bytes());
        z.extend(&body);
        central.extend(b"PK\x01\x02");
        central.extend(20u16.to_le_bytes());
        central.extend(&h[4..30]);
        central.extend([0u8; 6]);
        central.extend(0u32.to_le_bytes());
        central.extend(off.to_le_bytes());
        central.extend(name.as_bytes());
    }
    let cd = z.len() as u32;
    z.extend(&central);
    z.extend(b"PK\x05\x06\0\0\0\0");
    z.extend((sizes.len() as u16).to_le_bytes());
    z.extend((sizes.len() as u16).to_le_bytes());
    z.extend((central.len() as u32).to_le_bytes());
    z.extend(cd.to_le_bytes());
    z.extend(0u16.to_le_bytes());
    z
}

pub fn named_zip(files: &[(&str, Vec<u8>)], zip64: bool) -> Vec<u8> {
    let mut z = vec![];
    let mut central = vec![];
    for (name, body) in files {
        let off = z.len() as u64;
        let n = if zip64 { u32::MAX } else { body.len() as u32 };
        let mut local = vec![];
        let mut far = vec![];
        if zip64 {
            local.extend([1, 0, 16, 0]);
            local.extend((body.len() as u64).to_le_bytes());
            local.extend((body.len() as u64).to_le_bytes());
            far = local.clone();
            far[2] = 24;
            far.extend(off.to_le_bytes());
        }
        let mut h = vec![];
        h.extend(if zip64 { 45u16 } else { 20 }.to_le_bytes());
        h.extend([0, 0, 0, 0, 0, 0, 0x21, 0x5A]);
        h.extend(crc32fast::hash(body).to_le_bytes());
        h.extend(n.to_le_bytes());
        h.extend(n.to_le_bytes());
        h.extend((name.len() as u16).to_le_bytes());
        z.extend(b"PK\x03\x04");
        z.extend(&h);
        z.extend((local.len() as u16).to_le_bytes());
        z.extend(name.as_bytes());
        z.extend(&local);
        z.extend(body);
        central.extend(b"PK\x01\x02\x2D\0");
        central.extend(&h);
        central.extend((far.len() as u16).to_le_bytes());
        central.extend([0u8; 10]);
        central.extend(if zip64 { u32::MAX } else { off as u32 }.to_le_bytes());
        central.extend(name.as_bytes());
        central.extend(&far);
    }
    let cd = z.len() as u64;
    let n = files.len() as u64;
    z.extend(&central);
    if zip64 {
        let at = z.len() as u64;
        z.extend(b"PK\x06\x06");
        z.extend(44u64.to_le_bytes());
        z.extend([45, 0, 45, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        for v in [n, n, central.len() as u64, cd] {
            z.extend(v.to_le_bytes());
        }
        z.extend(b"PK\x06\x07\0\0\0\0");
        z.extend(at.to_le_bytes());
        z.extend(1u32.to_le_bytes());
    }
    z.extend(b"PK\x05\x06\0\0\0\0");
    for _ in 0..2 {
        z.extend(if zip64 { u16::MAX } else { n as u16 }.to_le_bytes());
    }
    for v in [central.len() as u32, cd as u32] {
        z.extend(if zip64 { u32::MAX } else { v }.to_le_bytes());
    }
    z.extend([0, 0]);
    z
}

pub fn office(rng: &mut Rng, k: Kind, n: usize) -> Vec<u8> {
    let main = match k {
        Kind::Docx => "word/document.xml",
        Kind::Xlsx => "xl/workbook.xml",
        Kind::Pptx => "ppt/presentation.xml",
        _ => "content.xml",
    };
    let mut files = match k {
        Kind::Odt => vec![(
            "mimetype",
            b"application/vnd.oasis.opendocument.text".to_vec(),
        )],
        Kind::Epub => vec![("mimetype", b"application/epub+zip".to_vec())],
        _ => vec![("[Content_Types].xml", b"<Types/>".to_vec())],
    };
    files.push((main, rng.bytes(n)));
    files.push(("docProps/thumbnail.jpeg", jpeg(rng, 700)));
    named_zip(&files, false)
}

fn atom(ty: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut b = (body.len() as u32 + 8).to_be_bytes().to_vec();
    b.extend(ty);
    b.extend(body);
    b
}

fn moov(chunks: &[u32]) -> Vec<u8> {
    let mut mvhd = vec![0u8; 100];
    mvhd[4..8].copy_from_slice(&3_800_000_000u32.to_be_bytes());
    mvhd[12..16].copy_from_slice(&1000u32.to_be_bytes());
    mvhd[16..20].copy_from_slice(&12_500u32.to_be_bytes());
    let mut stco = vec![0u8; 4];
    stco.extend((chunks.len() as u32).to_be_bytes());
    chunks.iter().for_each(|c| stco.extend(c.to_be_bytes()));
    let mut trak = atom(b"stbl", &atom(b"stco", &stco));
    for ty in [b"minf", b"mdia", b"trak"] {
        trak = atom(ty, &trak);
    }
    atom(b"moov", &[atom(b"mvhd", &mvhd), trak].concat())
}

pub fn mp4(rng: &mut Rng, media: usize, brand: &[u8; 4], moov_first: bool) -> Vec<u8> {
    let ftyp = atom(
        b"ftyp",
        &[&brand[..], &[0, 0, 2, 0], b"isom", &brand[..]].concat(),
    );
    let data = atom(b"mdat", &rng.bytes(media));
    let base = ftyp.len() + 8 + if moov_first { moov(&[0; 2]).len() } else { 0 };
    let index = moov(&[base as u32, (base + media / 2) as u32]);
    let free = atom(b"free", &[0; 24]);
    if moov_first {
        [ftyp, index, data, free].concat()
    } else {
        [ftyp, data, index, free].concat()
    }
}

pub fn heic(rng: &mut Rng, media: usize) -> Vec<u8> {
    let ftyp = atom(b"ftyp", b"heic\0\0\0\0mif1heic");
    let meta = |at: u32| {
        let mut iloc = vec![1, 0, 0, 0, 0x44, 0, 0, 1, 0, 1, 0, 0, 0, 0, 0, 1];
        iloc.extend(at.to_be_bytes());
        iloc.extend((media as u32).to_be_bytes());
        let hdlr = atom(b"hdlr", b"\0\0\0\0\0\0\0\0pict\0\0\0\0\0\0\0\0\0\0\0\0\0");
        atom(b"meta", &[vec![0; 4], hdlr, atom(b"iloc", &iloc)].concat())
    };
    let at = (ftyp.len() + meta(0).len() + 8) as u32;
    [ftyp, meta(at), atom(b"mdat", &rng.bytes(media))].concat()
}

pub fn mp3(rng: &mut Rng, frames: usize, info: bool, tag: bool) -> Vec<u8> {
    let mut m = b"ID3\x03\0\0\0\0\x02\x00".to_vec();
    m.resize(10 + 256, 0);
    let frame = |rng: &mut Rng| {
        let mut f = vec![0xFF, 0xFB, 0x90, 0x00];
        f.extend(rng.bytes(413));
        f
    };
    if info {
        let mut f = frame(rng);
        f[4..].fill(0);
        f[36..40].copy_from_slice(b"Info");
        f[43] = 1;
        f[44..48].copy_from_slice(&(frames as u32).to_be_bytes());
        m.extend(f);
    }
    for _ in 0..frames {
        m.extend(frame(rng));
    }
    if tag {
        let mut t = b"TAG".to_vec();
        t.resize(128, b' ');
        m.extend(t);
    }
    m
}

pub fn bmp(rng: &mut Rng, w: u32, h: u32) -> Vec<u8> {
    let row = (w * 3).div_ceil(4) * 4;
    let size = 54 + row * h;
    let mut b = b"BM".to_vec();
    b.extend(size.to_le_bytes());
    b.extend([0; 4]);
    b.extend(54u32.to_le_bytes());
    b.extend(40u32.to_le_bytes());
    b.extend(w.to_le_bytes());
    b.extend(h.to_le_bytes());
    b.extend(1u16.to_le_bytes());
    b.extend(24u16.to_le_bytes());
    b.extend(0u32.to_le_bytes());
    b.extend((row * h).to_le_bytes());
    b.extend([0x13, 0x0B, 0, 0, 0x13, 0x0B, 0, 0]);
    b.extend([0; 8]);
    b.extend(rng.bytes((row * h) as usize));
    b
}

pub fn wav(rng: &mut Rng, samples: usize) -> Vec<u8> {
    let data = samples * 2;
    let mut w = b"RIFF".to_vec();
    w.extend(((4 + 24 + 8 + data) as u32).to_le_bytes());
    w.extend(b"WAVEfmt ");
    w.extend(16u32.to_le_bytes());
    w.extend([1, 0, 1, 0]);
    w.extend(44_100u32.to_le_bytes());
    w.extend(88_200u32.to_le_bytes());
    w.extend([2, 0, 16, 0]);
    w.extend(b"data");
    w.extend((data as u32).to_le_bytes());
    w.extend(rng.bytes(data));
    w
}

pub struct Image {
    pub data: Vec<u8>,
    pub placed: Vec<(u64, Kind, Vec<u8>)>,
    pub rng: Rng,
}

impl Image {
    pub fn new(seed: u64) -> Image {
        Image {
            data: vec![],
            placed: vec![],
            rng: Rng::new(seed),
        }
    }
    pub fn filler(&mut self, n: usize) -> &mut Self {
        let b = self.rng.bytes(n);
        self.data.extend(b);
        self
    }
    pub fn zeros(&mut self, n: usize) -> &mut Self {
        self.data.resize(self.data.len() + n, 0);
        self
    }
    pub fn pad_to(&mut self, off: usize) -> &mut Self {
        assert!(off >= self.data.len(), "pad_to {off} < {}", self.data.len());
        self.filler(off - self.data.len())
    }
    pub fn put(&mut self, k: Kind, b: &[u8]) -> u64 {
        let off = self.data.len() as u64;
        self.data.extend(b);
        self.placed.push((off, k, b.to_vec()));
        off
    }
    pub fn raw(&mut self, b: &[u8]) -> u64 {
        let off = self.data.len() as u64;
        self.data.extend(b);
        off
    }
}

pub fn sha(b: &[u8]) -> String {
    Sha256::digest(b)
        .iter()
        .map(|x| format!("{x:02x}"))
        .collect()
}

pub struct Fx {
    pub dir: tempfile::TempDir,
    pub image: PathBuf,
    pub out: PathBuf,
}

pub fn setup(data: &[u8]) -> Fx {
    let dir = tempfile::tempdir().unwrap();
    let image = dir.path().join("disk.img");
    std::fs::write(&image, data).unwrap();
    let out = dir.path().join("out");
    std::fs::create_dir(&out).unwrap();
    Fx { dir, image, out }
}

pub const PLENTY: &FreeSpace = &|_: &Path| Ok(1 << 40);

pub fn run_opts(fx: &Fx, opts: &Options) -> Report {
    recover(
        &fx.image,
        &fx.out,
        opts,
        &AtomicBool::new(false),
        PLENTY,
        &mut |_| {},
    )
    .unwrap()
}

pub fn run(fx: &Fx) -> Report {
    run_opts(fx, &Options::default())
}

pub fn files_in(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

pub fn all_files(root: &Path) -> Vec<PathBuf> {
    let mut out = vec![];
    for e in std::fs::read_dir(root).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            out.extend(all_files(&p));
        } else {
            out.push(p);
        }
    }
    out
}
