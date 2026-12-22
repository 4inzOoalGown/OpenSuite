use crate::catalog::{clean_keyword, Photo, MAX_TEXT};
use crate::{Error, Result};
use quick_xml::events::{BytesStart, Event};
use quick_xml::name::{Namespace, ResolveResult};
use quick_xml::{NsReader, XmlVersion};
use std::collections::HashSet;
use std::io::Read;
use std::path::{Path, PathBuf};

pub const MAX_BYTES: u64 = 8 << 20;
pub const MAX_DEPTH: usize = 64;
pub const MAX_KEYWORDS: usize = 1000;

const RDF: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
const META: &str = "adobe:ns:meta/";
const XMP: &str = "http://ns.adobe.com/xap/1.0/";
const DC: &str = "http://purl.org/dc/elements/1.1/";
const DARKTABLE: &str = "http://darktable.sf.net/";
const OWN: &str = "openecosystem:ns:openphoto/1.0/";
const TOOL: &str = "OpenPhoto ";

pub fn sidecar(original: &Path) -> PathBuf {
    original.with_extension("xmp")
}

pub fn find(original: &Path) -> Option<PathBuf> {
    let ext = original.extension()?.to_string_lossy().to_string();
    [
        "xmp".into(),
        "XMP".into(),
        format!("{ext}.xmp"),
        format!("{ext}.XMP"),
    ]
    .iter()
    .map(|e| original.with_extension(e))
    .find(|p| p.is_file())
}

fn legal(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\r') || (c >= ' ' && c != '\u{fffe}' && c != '\u{ffff}')
}

fn esc(s: &str) -> String {
    s.chars()
        .filter(|c| legal(*c))
        .map(|c| match c {
            '\r' => "&#xD;".to_string(),
            '&' => "&amp;".to_string(),
            '<' => "&lt;".to_string(),
            '>' => "&gt;".to_string(),
            '"' => "&quot;".to_string(),
            c => c.to_string(),
        })
        .collect()
}

fn label(l: &str) -> &'static str {
    match l {
        "red" => "Red",
        "yellow" => "Yellow",
        "green" => "Green",
        "blue" => "Blue",
        "purple" => "Purple",
        _ => "",
    }
}

pub fn packet(p: &Photo) -> String {
    let rating = if p.flag == -1 { -1 } else { p.rating };
    let mut attrs = format!(
        "\n    xmp:Rating=\"{rating}\"\n    xmp:CreatorTool=\"{TOOL}{}\"",
        env!("CARGO_PKG_VERSION")
    );
    let l = label(&p.label);
    if !l.is_empty() {
        attrs += &format!("\n    xmp:Label=\"{l}\"");
    }
    let mut ns = String::new();
    if p.flag == -1 {
        ns = format!("\n    xmlns:openphoto=\"{OWN}\"");
        attrs += &format!("\n    openphoto:Rating=\"{}\"", p.rating);
    }
    let mut body = String::new();
    let alt = |tag: &str, v: &str| {
        format!(
            "   <dc:{tag}>\n    <rdf:Alt>\n     <rdf:li xml:lang=\"x-default\">{}</rdf:li>\n    </rdf:Alt>\n   </dc:{tag}>\n",
            esc(v)
        )
    };
    if !p.title.is_empty() {
        body += &alt("title", &p.title);
    }
    if !p.caption.is_empty() {
        body += &alt("description", &p.caption);
    }
    if !p.keywords.is_empty() {
        body += "   <dc:subject>\n    <rdf:Bag>\n";
        for k in &p.keywords {
            body += &format!("     <rdf:li>{}</rdf:li>\n", esc(k));
        }
        body += "    </rdf:Bag>\n   </dc:subject>\n";
    }
    format!(
        "<?xpacket begin=\"\u{feff}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>\n<x:xmpmeta xmlns:x=\"adobe:ns:meta/\">\n <rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\n  <rdf:Description rdf:about=\"\"\n    xmlns:xmp=\"http://ns.adobe.com/xap/1.0/\"\n    xmlns:dc=\"http://purl.org/dc/elements/1.1/\"{ns}{attrs}>\n{body}  </rdf:Description>\n </rdf:RDF>\n</x:xmpmeta>\n<?xpacket end=\"w\"?>\n"
    )
}

pub fn write(p: &Photo, overwrite: bool) -> Result<PathBuf> {
    let path = sidecar(Path::new(&p.path));
    let bytes = packet(p);
    if overwrite {
        crate::write_atomic(&path, bytes.as_bytes())?;
    } else {
        crate::write_new(&path, bytes.as_bytes())?;
    }
    Ok(path)
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Sidecar {
    pub path: PathBuf,
    pub rating: Option<i64>,
    pub rejected: Option<bool>,
    pub label: Option<String>,
    pub title: Option<String>,
    pub caption: Option<String>,
    pub keywords: Option<Vec<String>>,
    pub skipped: Vec<&'static str>,
}

#[derive(Clone, Copy, PartialEq)]
enum Prop {
    Rating,
    OwnRating,
    Label,
    ColorLabels,
    Tool,
    Title,
    Description,
    Subject,
}

#[derive(Clone, Copy, PartialEq)]
enum Node {
    Meta,
    Rdf,
    Desc,
    Prop(Prop),
    List(Prop),
    Item(Prop),
    Other,
}

#[derive(Default)]
struct Raw {
    rating: Option<String>,
    own_rating: Option<String>,
    label: Option<String>,
    color_labels: Vec<String>,
    tool: Option<String>,
    title: Vec<(bool, String)>,
    description: Vec<(bool, String)>,
    subject: Vec<String>,
}

impl Raw {
    fn put(&mut self, p: Prop, default: bool, v: String) {
        match p {
            Prop::Rating => self.rating = Some(v),
            Prop::OwnRating => self.own_rating = Some(v),
            Prop::Label => self.label = Some(v),
            Prop::ColorLabels => self.color_labels.push(v),
            Prop::Tool => self.tool = Some(v),
            Prop::Title => self.title.push((default, v)),
            Prop::Description => self.description.push((default, v)),
            Prop::Subject => self.subject.push(v),
        }
    }
}

fn prop(ns: &str, local: &str) -> Option<Prop> {
    Some(match (ns, local) {
        (XMP, "Rating") => Prop::Rating,
        (XMP, "Label") => Prop::Label,
        (XMP, "CreatorTool") => Prop::Tool,
        (OWN, "Rating") => Prop::OwnRating,
        (DARKTABLE, "colorlabels") => Prop::ColorLabels,
        (DC, "title") => Prop::Title,
        (DC, "description") => Prop::Description,
        (DC, "subject") => Prop::Subject,
        _ => return None,
    })
}

fn invalid(detail: impl std::fmt::Display) -> Error {
    Error::new("xmp_invalid", format!("not a readable XMP file: {detail}"))
        .with("detail", detail.to_string())
}

fn bound<'a>(r: &ResolveResult<'a>) -> &'a str {
    match r {
        ResolveResult::Bound(Namespace(n)) => n,
        _ => "",
    }
}

fn child(parent: Option<Node>, ns: &str, local: &str) -> Node {
    match (parent, ns, local) {
        (None, META, "xmpmeta") => Node::Meta,
        (None | Some(Node::Meta), RDF, "RDF") => Node::Rdf,
        (Some(Node::Rdf), RDF, "Description") => Node::Desc,
        (Some(Node::Desc), _, _) => prop(ns, local).map_or(Node::Other, Node::Prop),
        (Some(Node::Prop(p)), RDF, "Alt" | "Bag" | "Seq") => Node::List(p),
        (Some(Node::List(p)), RDF, "li") => Node::Item(p),
        _ => Node::Other,
    }
}

fn values(xml: &str) -> Result<Raw> {
    let mut r = NsReader::from_str(xml);
    r.config_mut().expand_empty_elements = true;
    let mut raw = Raw::default();
    let mut stack: Vec<Node> = Vec::new();
    let (mut text, mut default, mut listed, mut found) = (String::new(), false, false, false);
    loop {
        match r.read_event().map_err(invalid)? {
            Event::Start(e) => {
                if stack.len() >= MAX_DEPTH {
                    return Err(invalid("nested too deeply"));
                }
                let (ns, local) = r.resolver().resolve_element(e.name());
                let node = child(stack.last().copied(), bound(&ns), local.into_inner());
                let attrs = attributes(&r, &e)?;
                match node {
                    Node::Rdf => found = true,
                    Node::Desc => {
                        for (ns, local, v) in attrs {
                            if let Some(p) = prop(&ns, &local) {
                                raw.put(p, true, v);
                            }
                        }
                    }
                    Node::Prop(_) => {
                        text.clear();
                        listed = false;
                    }
                    Node::List(_) => listed = true,
                    Node::Item(_) => {
                        text.clear();
                        default = attrs.iter().any(|a| a.1 == "lang" && a.2 == "x-default");
                    }
                    _ => {}
                }
                stack.push(node);
            }
            Event::End(_) => match stack.pop() {
                Some(Node::Item(p)) => raw.put(p, default, std::mem::take(&mut text)),
                Some(Node::Prop(p)) if !listed => raw.put(p, true, text.trim().to_string()),
                Some(_) => {}
                None => return Err(invalid("unexpected end tag")),
            },
            Event::Text(t) => push(&stack, &mut text, &t.xml10_content()),
            Event::CData(t) => push(&stack, &mut text, &t.xml10_content()),
            Event::GeneralRef(e) => {
                let c = match e.resolve_char_ref().map_err(invalid)? {
                    Some(c) => c,
                    None => match &*e {
                        "amp" => '&',
                        "lt" => '<',
                        "gt" => '>',
                        "quot" => '"',
                        "apos" => '\'',
                        _ => return Err(invalid("unknown entity")),
                    },
                };
                push(&stack, &mut text, c.encode_utf8(&mut [0; 4]));
            }
            Event::DocType(_) => return Err(invalid("DOCTYPE is not allowed")),
            Event::Eof => break,
            _ => {}
        }
    }
    if !stack.is_empty() {
        return Err(invalid("the file is cut off"));
    }
    if !found {
        return Err(invalid("no XMP data"));
    }
    Ok(raw)
}

fn push(stack: &[Node], text: &mut String, s: &str) {
    if matches!(stack.last(), Some(Node::Prop(_) | Node::Item(_))) {
        text.push_str(s);
    }
}

fn attributes(r: &NsReader<&[u8]>, e: &BytesStart) -> Result<Vec<(String, String, String)>> {
    e.attributes()
        .map(|a| {
            let a = a.map_err(invalid)?;
            let (ns, local) = r.resolver().resolve_attribute(a.key);
            let v = a
                .normalized_value(XmlVersion::Implicit1_0)
                .map_err(invalid)?;
            Ok((
                bound(&ns).to_string(),
                local.into_inner().to_string(),
                v.into_owned(),
            ))
        })
        .collect()
}

fn label_key(s: &str) -> Option<&'static str> {
    Some(match s.trim().to_lowercase().as_str() {
        "red" | "rot" => "red",
        "yellow" | "gelb" => "yellow",
        "green" | "grün" => "green",
        "blue" | "blau" => "blue",
        "purple" | "violett" | "lila" => "purple",
        _ => return None,
    })
}

fn stars(s: &str) -> Option<i64> {
    let v: f64 = s.trim().parse().ok()?;
    (-1.0..=5.0).contains(&v).then(|| v.round() as i64)
}

fn localized(v: Vec<(bool, String)>) -> Option<String> {
    let i = v.iter().position(|x| x.0).unwrap_or(0);
    v.into_iter().nth(i).map(|x| x.1).filter(|s| !s.is_empty())
}

pub fn parse(bytes: &[u8]) -> Result<Sidecar> {
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    let raw = values(std::str::from_utf8(bytes).map_err(|_| invalid("not UTF-8"))?)?;
    let complete = raw.tool.is_some_and(|t| t.starts_with(TOOL));
    let mut s = Sidecar::default();
    if let Some(v) = raw.rating.filter(|v| !v.trim().is_empty()) {
        match stars(&v) {
            Some(n) if n < 0 => {
                s.rejected = Some(true);
                s.rating = raw.own_rating.and_then(|v| stars(&v)).filter(|n| *n >= 0);
            }
            Some(n) => {
                s.rejected = Some(false);
                s.rating = Some(n);
            }
            None => s.skipped.push("rating"),
        }
    }
    let dt = raw.color_labels.first().and_then(|v| {
        let i: usize = v.trim().parse().ok()?;
        crate::catalog::LABELS.get(i + 1).copied()
    });
    match raw.label.filter(|v| !v.trim().is_empty()) {
        Some(v) => match label_key(&v) {
            Some(l) => s.label = Some(l.into()),
            None => s.skipped.push("label"),
        },
        None => s.label = dt.map(String::from),
    }
    s.title = localized(raw.title);
    s.caption = localized(raw.description);
    for (k, v) in [("title", &mut s.title), ("caption", &mut s.caption)] {
        if v.as_ref().is_some_and(|v| v.chars().count() > MAX_TEXT) {
            *v = None;
            s.skipped.push(k);
        }
    }
    let mut seen = HashSet::new();
    let mut words = Vec::new();
    let too_many = raw.subject.len() > MAX_KEYWORDS;
    let mut bad = too_many;
    for k in raw.subject.iter().filter(|_| !too_many) {
        match clean_keyword(k) {
            Ok(k) if seen.insert(k.to_ascii_lowercase()) => words.push(k),
            Ok(_) => {}
            Err(_) => bad |= !k.trim().is_empty(),
        }
    }
    if bad {
        s.skipped.push("keywords");
    }
    s.keywords = (!words.is_empty()).then_some(words);
    if complete {
        for (k, v) in [
            ("label", &mut s.label),
            ("title", &mut s.title),
            ("caption", &mut s.caption),
        ] {
            if !s.skipped.contains(&k) {
                v.get_or_insert_default();
            }
        }
        if !s.skipped.contains(&"keywords") {
            s.keywords.get_or_insert_default();
        }
    }
    Ok(s)
}

pub fn read(path: &Path) -> Result<Sidecar> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|f| f.take(MAX_BYTES + 1).read_to_end(&mut bytes))
        .map_err(|e| Error::io(path, &e))?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(
            Error::new("too_large", "the sidecar is too large").with("max", MAX_BYTES >> 20)
        );
    }
    Ok(Sidecar {
        path: path.to_path_buf(),
        ..parse(&bytes)?
    })
}

impl Sidecar {
    pub fn flag(&self, old: i64) -> i64 {
        match self.rejected {
            Some(true) => -1,
            Some(false) if old < 0 => 0,
            _ => old,
        }
    }
    pub fn changes(&self, p: &Photo) -> Vec<&'static str> {
        let differs = |v: &Option<String>, old: &str| v.as_ref().is_some_and(|v| v != old);
        let words = |v: &[String]| v.iter().cloned().collect::<HashSet<_>>();
        [
            (
                "rating",
                self.rating.is_some_and(|r| r != p.rating) || self.flag(p.flag) != p.flag,
            ),
            ("label", differs(&self.label, &p.label)),
            ("title", differs(&self.title, &p.title)),
            ("caption", differs(&self.caption, &p.caption)),
            (
                "keywords",
                self.keywords
                    .as_ref()
                    .is_some_and(|k| words(k) != words(&p.keywords)),
            ),
        ]
        .into_iter()
        .filter(|x| x.1)
        .map(|x| x.0)
        .collect()
    }
    pub fn issues(&self) -> Vec<crate::import::Failed> {
        self.skipped
            .iter()
            .map(|f| {
                let e = Error::new("xmp_value", format!("{f} was not taken")).with("field", *f);
                crate::import::Failed::new(&self.path, e)
            })
            .collect()
    }
}

const JPEG_ID: &[u8] = b"http://ns.adobe.com/xap/1.0/\0";
const JPEG_MAX: usize = 65502;

pub fn embed_jpeg(file: &[u8], packet: &str) -> Result<Vec<u8>> {
    if packet.len() > JPEG_MAX {
        return Err(Error::new(
            "xmp_too_long",
            "rating, title, caption and keywords are too long to be embedded in a JPEG",
        ));
    }
    let mut at = 2;
    while let Some(&[0xff, 0xe0 | 0xe1, a, b]) = file.get(at..at + 4) {
        at += 2 + usize::from(u16::from_be_bytes([a, b]));
    }
    let at = at.min(file.len());
    let len = (2 + JPEG_ID.len() + packet.len()) as u16;
    let mut out = Vec::with_capacity(file.len() + packet.len() + 40);
    out.extend_from_slice(&file[..at]);
    out.extend_from_slice(&[0xff, 0xe1]);
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(JPEG_ID);
    out.extend_from_slice(packet.as_bytes());
    out.extend_from_slice(&file[at..]);
    Ok(out)
}

fn crc(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(!0u32, |c, b| {
        (0..8).fold(c ^ u32::from(*b), |c, _| {
            (c >> 1) ^ (0xedb8_8320 & (c & 1).wrapping_neg())
        })
    })
}

pub fn embed_png(file: &[u8], packet: &str) -> Vec<u8> {
    let mut at = 8;
    while let Some(&[a, b, c, d, ref kind @ ..]) = file.get(at..at + 8) {
        if kind == b"IDAT" {
            break;
        }
        at += 12 + u32::from_be_bytes([a, b, c, d]) as usize;
    }
    let at = at.min(file.len());
    let mut chunk = b"iTXtXML:com.adobe.xmp\0\0\0\0\0".to_vec();
    chunk.extend_from_slice(packet.as_bytes());
    let mut out = Vec::with_capacity(file.len() + chunk.len() + 8);
    out.extend_from_slice(&file[..at]);
    out.extend_from_slice(&(chunk.len() as u32 - 4).to_be_bytes());
    out.extend_from_slice(&chunk);
    out.extend_from_slice(&crc(&chunk).to_be_bytes());
    out.extend_from_slice(&file[at..]);
    out
}
