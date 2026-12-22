use super::{decode, extract, html, split_lines, Extracted, Format, Outcome, Problem};
use super::{SegKind, Segment, Unit, MAX_PART};
use mail_parser::{Address, Message, MessageParser, MessagePart, MimeHeaders, PartType};
use std::borrow::Cow;
use std::collections::HashMap;
use std::io::{Cursor, Read};
use std::path::Path;
use std::time::{Duration, Instant};

const MAX_DEPTH: u32 = 3;
const MAX_FILES: u32 = 100;
const MAX_NESTED: usize = 500;
const MAX_TEXT: usize = 64 * 1024 * 1024;
const MAX_READ: u64 = 256 * 1024 * 1024;
const MAX_TIME: Duration = Duration::from_secs(30);

struct Budget {
    files: u32,
    text: usize,
    read: u64,
    end: Instant,
}

impl Budget {
    fn new() -> Budget {
        Budget {
            files: MAX_FILES,
            text: MAX_TEXT,
            read: MAX_READ,
            end: Instant::now() + MAX_TIME,
        }
    }
    fn take(&mut self) -> Result<(), Problem> {
        if self.files == 0 || self.text == 0 || Instant::now() > self.end {
            return Err(Problem::error("limit for attachments reached"));
        }
        self.files -= 1;
        Ok(())
    }
}

#[derive(Default)]
struct Mail {
    subject: String,
    from: String,
    to: String,
    cc: String,
    date: String,
    body: String,
    files: Vec<(String, Option<Outcome>)>,
}

fn one_line(s: &str) -> String {
    s.split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn file_name(s: &str) -> String {
    let s = one_line(s);
    let s = s.rsplit(['/', '\\']).next().unwrap_or("").trim();
    s.chars().take(200).collect()
}

fn read_file(name: &str, bytes: &[u8], depth: u32, budget: &mut Budget) -> Option<Outcome> {
    let format = Format::of(Path::new(name))?;
    if let Err(p) = budget.take() {
        return Some(Err(p));
    }
    let out = match format {
        Format::Eml | Format::Msg if depth >= MAX_DEPTH => {
            Err(Problem::error("messages are nested too deeply"))
        }
        Format::Eml => eml_at(bytes, depth + 1, budget),
        Format::Msg => msg_at(bytes, depth + 1, budget),
        _ => extract(format, name, bytes),
    };
    Some(within(out, budget))
}

fn within(out: Outcome, budget: &mut Budget) -> Outcome {
    let e = out?;
    match budget.text.checked_sub(e.chars()) {
        Some(left) => {
            budget.text = left;
            Ok(e)
        }
        None => {
            budget.text = 0;
            Err(Problem::error("limit for attachments reached"))
        }
    }
}

fn finish(m: Mail) -> Extracted {
    let mut head = String::new();
    for (k, v) in [
        ("Subject", &m.subject),
        ("From", &m.from),
        ("To", &m.to),
        ("Cc", &m.cc),
        ("Date", &m.date),
    ] {
        if !v.is_empty() {
            head.push_str(&format!("{k}: {v}\n"));
        }
    }
    if !m.files.is_empty() {
        let names: Vec<&str> = m.files.iter().map(|(n, _)| n.as_str()).collect();
        head.push_str(&format!("Attachments: {}\n", names.join(", ")));
    }
    let body = crate::text::clean(&m.body);
    let mut out = split_lines(&format!("{head}\n{body}"), Unit::Line);
    out.title = (!m.subject.is_empty()).then_some(m.subject);
    let mut failed: Vec<String> = Vec::new();
    for (name, r) in m.files {
        match r {
            None => {}
            Some(Err(p)) => failed.push(format!("{name} ({})", p.detail)),
            Some(Ok(e)) => {
                if let Some(n) = &e.note {
                    failed.push(format!("{name}: {n}"));
                }
                attach(&mut out, &name, e);
            }
        }
    }
    out.pages = out.segments.len() as u32;
    if !failed.is_empty() {
        let list: String = failed.join(", ").chars().take(500).collect();
        out.note = Some(format!("attachments not read: {list}"));
    }
    out
}

fn attach(out: &mut Extracted, name: &str, e: Extracted) {
    let segs: Vec<Segment> = e
        .segments
        .into_iter()
        .filter(|s| !s.text.trim().is_empty())
        .collect();
    let total = segs
        .iter()
        .filter(|s| s.kind != SegKind::Attachment)
        .count();
    for (i, s) in segs.into_iter().enumerate() {
        let label = match s.kind {
            SegKind::Attachment => format!("{name} › {}", s.label),
            SegKind::Sheet if !s.label.is_empty() => format!("{name} › {}", s.label),
            _ if total > 1 => format!("{name} ({}/{total})", i + 1),
            _ => name.to_string(),
        };
        out.segments.push(Segment {
            kind: SegKind::Attachment,
            n: out.segments.len() as u32 + 1,
            label,
            ..s
        });
    }
}

fn person(name: Option<&str>, mail: Option<&str>) -> String {
    let name = one_line(name.unwrap_or(""));
    let mail = one_line(mail.unwrap_or(""));
    match (name.is_empty() || name == mail, mail.is_empty()) {
        (true, _) => mail,
        (false, true) => name,
        (false, false) => format!("{name} <{mail}>"),
    }
}

fn people(a: Option<&Address<'_>>) -> String {
    a.into_iter()
        .flat_map(|a| a.iter())
        .map(|p| person(p.name.as_deref(), p.address.as_deref()))
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join(", ")
}

pub fn eml(bytes: &[u8]) -> Outcome {
    eml_at(bytes, 0, &mut Budget::new())
}

fn nested(bytes: &[u8]) -> usize {
    const KEY: &[u8] = b"message/";
    bytes
        .windows(KEY.len())
        .filter(|w| w.eq_ignore_ascii_case(KEY))
        .take(MAX_NESTED + 1)
        .count()
}

fn eml_at(bytes: &[u8], depth: u32, budget: &mut Budget) -> Outcome {
    if nested(bytes) > MAX_NESTED {
        return Err(Problem::error("too many nested messages"));
    }
    let m = MessageParser::default()
        .parse(bytes)
        .ok_or_else(|| Problem::error("not an e-mail message"))?;
    if m.from().is_none() && m.subject().is_none() && m.date().is_none() && m.to().is_none() {
        return Err(Problem::error("not an e-mail message"));
    }
    message(&m, depth, budget)
}

fn message(m: &Message<'_>, depth: u32, budget: &mut Budget) -> Outcome {
    let mut out = Mail {
        subject: one_line(m.subject().unwrap_or("")),
        from: people(m.from()),
        to: people(m.to()),
        cc: people(m.cc()),
        date: m.date().map_or(String::new(), |d| {
            format!(
                "{:04}-{:02}-{:02} {:02}:{:02}",
                d.year, d.month, d.day, d.hour, d.minute
            )
        }),
        ..Mail::default()
    };
    for p in m.text_bodies() {
        let t: Cow<str> = match &p.body {
            PartType::Text(t) => Cow::Borrowed(t.as_ref()),
            PartType::Html(t) => Cow::Owned(html::to_text(t).1),
            _ => continue,
        };
        out.body.push_str(&t);
        out.body.push('\n');
    }
    for p in m.attachments() {
        let (name, r) = file(p, depth, budget);
        if !name.is_empty() {
            out.files.push((name, r));
        }
    }
    Ok(finish(out))
}

fn file(p: &MessagePart<'_>, depth: u32, budget: &mut Budget) -> (String, Option<Outcome>) {
    let name = file_name(p.attachment_name().unwrap_or(""));
    if let PartType::Message(m) = &p.body {
        let name = if name.is_empty() {
            let s = file_name(m.subject().unwrap_or(""));
            format!("{}.eml", if s.is_empty() { "message" } else { &s })
        } else {
            name
        };
        let r = if depth >= MAX_DEPTH {
            Err(Problem::error("messages are nested too deeply"))
        } else {
            budget
                .take()
                .and_then(|_| message(m, depth + 1, budget))
                .and_then(|e| within(Ok(e), budget))
        };
        return (name, Some(r));
    }
    let r = if name.is_empty() {
        None
    } else {
        read_file(&name, p.contents(), depth, budget)
    };
    (name, r)
}

type Msg<'a> = cfb::CompoundFile<Cursor<&'a [u8]>>;

pub fn msg(bytes: &[u8]) -> Outcome {
    msg_at(bytes, 0, &mut Budget::new())
}

fn msg_at(bytes: &[u8], depth: u32, budget: &mut Budget) -> Outcome {
    let mut f = cfb::CompoundFile::open(Cursor::new(bytes))
        .map_err(|e| Problem::error(format!("not an Outlook message: {e}")))?;
    if !f.is_stream("/__properties_version1.0") {
        return Err(Problem::error("not an Outlook message"));
    }
    msg_message(&mut f, "", depth, budget)
}

fn stream(f: &mut Msg<'_>, path: &str, budget: &mut Budget) -> Result<Option<Vec<u8>>, Problem> {
    if !f.is_stream(path) {
        return Ok(None);
    }
    let mut s = f
        .open_stream(path)
        .map_err(|e| Problem::error(e.to_string()))?;
    let max = MAX_PART.min(budget.read);
    if s.len() > max {
        return Err(Problem::new(
            "too_large",
            "a part of the message is too large",
        ));
    }
    let mut buf = Vec::new();
    (&mut s)
        .take(max)
        .read_to_end(&mut buf)
        .map_err(|e| Problem::error(e.to_string()))?;
    budget.read -= buf.len() as u64;
    Ok(Some(buf))
}

fn prop(
    f: &mut Msg<'_>,
    at: &str,
    id: &str,
    budget: &mut Budget,
) -> Result<Option<String>, Problem> {
    if let Some(b) = stream(f, &format!("{at}/__substg1.0_{id}001F"), budget)? {
        let units: Vec<u16> = b
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect();
        return Ok(Some(String::from_utf16_lossy(&units)));
    }
    Ok(stream(f, &format!("{at}/__substg1.0_{id}001E"), budget)?.map(|b| decode(&b)))
}

fn fixed(
    f: &mut Msg<'_>,
    at: &str,
    header: usize,
    budget: &mut Budget,
) -> Result<HashMap<u32, u64>, Problem> {
    let b = stream(f, &format!("{at}/__properties_version1.0"), budget)?.unwrap_or_default();
    Ok(b.get(header..)
        .unwrap_or(&[])
        .as_chunks::<16>()
        .0
        .iter()
        .map(|c| {
            let v = u64::from_le_bytes([c[8], c[9], c[10], c[11], c[12], c[13], c[14], c[15]]);
            (u32::from_le_bytes([c[0], c[1], c[2], c[3]]), v)
        })
        .collect())
}

fn storages(f: &Msg<'_>, at: &str, prefix: &str) -> Vec<String> {
    let dir = if at.is_empty() { "/" } else { at };
    let mut v: Vec<String> = f
        .read_storage(dir)
        .into_iter()
        .flatten()
        .filter(|e| e.is_storage() && e.name().starts_with(prefix))
        .map(|e| format!("{at}/{}", e.name()))
        .take(2000)
        .collect();
    v.sort();
    v
}

fn msg_message(f: &mut Msg<'_>, at: &str, depth: u32, budget: &mut Budget) -> Outcome {
    let mut out = Mail::default();
    let props = fixed(f, at, if at.is_empty() { 32 } else { 24 }, budget)?;
    if let Some(t) = [0x0039_0040, 0x0E06_0040].iter().find_map(|k| props.get(k)) {
        let ms = (t / 10_000) as i64 - 11_644_473_600_000;
        let iso = crate::iso(ms).replace('T', " ");
        out.date = format!("{} UTC", iso.trim_end_matches('Z'));
    }
    out.subject = one_line(&prop(f, at, "0037", budget)?.unwrap_or_default());
    let name = prop(f, at, "0C1A", budget)?;
    let mut mail = prop(f, at, "5D01", budget)?;
    if mail.is_none() {
        mail = prop(f, at, "0C1F", budget)?.filter(|m| m.contains('@'));
    }
    out.from = person(name.as_deref(), mail.as_deref());
    let (mut to, mut cc) = (Vec::new(), Vec::new());
    for r in storages(f, at, "__recip_version1.0_#") {
        let kind = fixed(f, &r, 8, budget)?
            .get(&0x0C15_0003)
            .map_or(1, |v| *v as u32);
        let name = prop(f, &r, "3001", budget)?;
        let mut mail = prop(f, &r, "39FE", budget)?;
        if mail.is_none() {
            mail = prop(f, &r, "3003", budget)?.filter(|m| m.contains('@'));
        }
        let p = person(name.as_deref(), mail.as_deref());
        if !p.is_empty() {
            if kind == 2 { &mut cc } else { &mut to }.push(p);
        }
    }
    out.to = to.join(", ");
    out.cc = cc.join(", ");
    out.body = prop(f, at, "1000", budget)?.unwrap_or_default();
    if out.body.trim().is_empty() {
        let mut h = prop(f, at, "1013", budget)?;
        if h.is_none() {
            h = stream(f, &format!("{at}/__substg1.0_10130102"), budget)?.map(|b| decode(&b));
        }
        out.body = h.map_or(String::new(), |h| html::to_text(&h).1);
    }
    for a in storages(f, at, "__attach_version1.0_#") {
        let mut name = prop(f, &a, "3707", budget)?;
        if name.is_none() {
            name = prop(f, &a, "3704", budget)?;
        }
        if name.is_none() {
            name = prop(f, &a, "3001", budget)?;
        }
        let mut name = file_name(&name.unwrap_or_default());
        let inner = format!("{a}/__substg1.0_3701000D");
        let r = if f.is_storage(&inner) {
            if name.is_empty() {
                name = "message".into();
            }
            if Format::of(Path::new(&name)) != Some(Format::Msg) {
                name.push_str(".msg");
            }
            if depth >= MAX_DEPTH {
                Some(Err(Problem::error("messages are nested too deeply")))
            } else {
                Some(
                    budget
                        .take()
                        .and_then(|_| msg_message(f, &inner, depth + 1, budget))
                        .and_then(|e| within(Ok(e), budget)),
                )
            }
        } else if name.is_empty() || Format::of(Path::new(&name)).is_none() {
            None
        } else {
            match stream(f, &format!("{a}/__substg1.0_37010102"), budget) {
                Ok(b) => read_file(&name, &b.unwrap_or_default(), depth, budget),
                Err(p) => Some(Err(p)),
            }
        };
        if !name.is_empty() {
            out.files.push((name, r));
        }
    }
    Ok(finish(out))
}
