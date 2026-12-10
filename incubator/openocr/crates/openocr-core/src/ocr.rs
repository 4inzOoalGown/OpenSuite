use crate::{Error, Result};
use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, XmlVersion};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct BBox {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}

impl BBox {
    pub fn width(&self) -> i32 {
        self.x1 - self.x0
    }
    pub fn height(&self) -> i32 {
        self.y1 - self.y0
    }
    fn union(self, o: BBox) -> BBox {
        BBox {
            x0: self.x0.min(o.x0),
            y0: self.y0.min(o.y0),
            x1: self.x1.max(o.x1),
            y1: self.y1.max(o.y1),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Word {
    pub text: String,
    pub conf: f32,
    pub bbox: BBox,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Line {
    pub block: u32,
    pub par: u32,
    pub bbox: BBox,
    pub baseline: Option<(f32, f32)>,
    pub words: Vec<Word>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct OcrPage {
    pub width: u32,
    pub height: u32,
    pub lines: Vec<Line>,
}

impl OcrPage {
    pub fn words(&self) -> impl Iterator<Item = &Word> {
        self.lines.iter().flat_map(|l| l.words.iter())
    }
    pub fn word_count(&self) -> usize {
        self.words().count()
    }
    pub fn mean_conf(&self) -> Option<f32> {
        let (n, s) = self
            .words()
            .fold((0usize, 0f64), |(n, s), w| (n + 1, s + w.conf as f64));
        (n > 0).then(|| (s / n as f64) as f32)
    }
    pub fn low_conf_count(&self, threshold: f32) -> usize {
        self.words().filter(|w| w.conf < threshold).count()
    }
    pub fn text_with(&self, edits: &BTreeMap<usize, String>) -> String {
        let mut out = String::new();
        let mut idx = 0;
        let mut prev: Option<(u32, u32)> = None;
        for l in &self.lines {
            let mut parts = Vec::new();
            for w in &l.words {
                let t = edits.get(&idx).map(String::as_str).unwrap_or(&w.text);
                if !t.is_empty() {
                    parts.push(t.to_string());
                }
                idx += 1;
            }
            if parts.is_empty() {
                continue;
            }
            if let Some(p) = prev {
                out.push('\n');
                if p != (l.block, l.par) {
                    out.push('\n');
                }
            }
            out.push_str(&parts.join(" "));
            prev = Some((l.block, l.par));
        }
        out
    }
    pub fn text(&self) -> String {
        self.text_with(&BTreeMap::new())
    }
}

pub fn parse_tsv(s: &str) -> Result<OcrPage> {
    let mut page = OcrPage::default();
    let mut lines: Vec<((u32, u32, u32, u32), Line)> = Vec::new();
    for (n, row) in s.lines().enumerate() {
        if n == 0 && row.starts_with("level") {
            continue;
        }
        if row.trim().is_empty() {
            continue;
        }
        let f: Vec<&str> = row.splitn(12, '\t').collect();
        if f.len() < 11 {
            return Err(Error::new(
                "ocr_output",
                format!("TSV line {}: {} fields", n + 1, f.len()),
            )
            .with("line", n + 1));
        }
        let num = |i: usize| -> Result<i64> {
            f[i].trim().parse::<i64>().map_err(|_| {
                Error::new(
                    "ocr_output",
                    format!("TSV line {}: bad number {:?}", n + 1, f[i]),
                )
                .with("line", n + 1)
            })
        };
        let level = num(0)?;
        let key = (
            num(1)? as u32,
            num(2)? as u32,
            num(3)? as u32,
            num(4)? as u32,
        );
        let (l, t, w, h) = (
            num(6)? as i32,
            num(7)? as i32,
            num(8)? as i32,
            num(9)? as i32,
        );
        let bbox = BBox {
            x0: l,
            y0: t,
            x1: l + w,
            y1: t + h,
        };
        let conf: f32 = f[10].trim().parse().map_err(|_| {
            Error::new("ocr_output", format!("TSV line {}: bad confidence", n + 1))
                .with("line", n + 1)
        })?;
        let text = f.get(11).copied().unwrap_or("");
        match level {
            1 => {
                page.width = page.width.max(w.max(0) as u32);
                page.height = page.height.max(h.max(0) as u32);
            }
            4 => lines.push((
                key,
                Line {
                    block: key.1,
                    par: key.2,
                    bbox,
                    baseline: None,
                    words: Vec::new(),
                },
            )),
            5 => {
                if text.trim().is_empty() {
                    continue;
                }
                let pos = match lines.iter().rposition(|(k, _)| *k == key) {
                    Some(p) => p,
                    None => {
                        lines.push((
                            key,
                            Line {
                                block: key.1,
                                par: key.2,
                                bbox,
                                baseline: None,
                                words: Vec::new(),
                            },
                        ));
                        lines.len() - 1
                    }
                };
                lines[pos].1.words.push(Word {
                    text: text.trim().to_string(),
                    conf: conf.max(0.0),
                    bbox,
                });
            }
            _ => {}
        }
    }
    page.lines = lines
        .into_iter()
        .map(|(_, l)| l)
        .filter(|l| !l.words.is_empty())
        .collect();
    Ok(page)
}

fn title_props(title: &str) -> BTreeMap<String, Vec<String>> {
    title
        .split(';')
        .filter_map(|p| {
            let mut it = p.split_whitespace();
            let k = it.next()?.to_string();
            Some((k, it.map(|x| x.trim_matches('"').to_string()).collect()))
        })
        .collect()
}

fn bbox_of(p: &BTreeMap<String, Vec<String>>) -> Option<BBox> {
    let v = p.get("bbox")?;
    if v.len() != 4 {
        return None;
    }
    let n: Vec<i32> = v.iter().filter_map(|x| x.parse().ok()).collect();
    (n.len() == 4).then(|| BBox {
        x0: n[0],
        y0: n[1],
        x1: n[2],
        y1: n[3],
    })
}

fn attr(e: &BytesStart, name: &str) -> Option<String> {
    e.try_get_attribute(name).ok().flatten().and_then(|a| {
        a.normalized_value(XmlVersion::Implicit1_0)
            .ok()
            .map(|v| v.into_owned())
    })
}

const LINE_CLASSES: [&str; 4] = ["ocr_line", "ocr_header", "ocr_caption", "ocr_textfloat"];

pub fn parse_hocr(s: &str) -> Result<OcrPage> {
    let mut r = Reader::from_str(s);
    r.config_mut().check_end_names = false;
    let mut page = OcrPage::default();
    let mut stack: Vec<Option<&'static str>> = Vec::new();
    let (mut block, mut par) = (0u32, 0u32);
    let mut line: Option<Line> = None;
    let mut word: Option<Word> = None;
    let err = |e: quick_xml::Error, pos: u64| {
        Error::new("ocr_output", format!("hOCR at byte {pos}: {e}"))
    };
    loop {
        let ev = r.read_event().map_err(|e| err(e, r.buffer_position()))?;
        match ev {
            Event::Start(ref e) | Event::Empty(ref e) => {
                let empty = matches!(ev, Event::Empty(_));
                let class = attr(e, "class").unwrap_or_default();
                let props = title_props(&attr(e, "title").unwrap_or_default());
                let mut role: Option<&'static str> = None;
                if class == "ocr_page" {
                    if let Some(b) = bbox_of(&props) {
                        page.width = b.x1.max(0) as u32;
                        page.height = b.y1.max(0) as u32;
                    }
                    role = Some("page");
                } else if class == "ocr_carea" {
                    block += 1;
                    role = Some("block");
                } else if class == "ocr_par" {
                    par += 1;
                    role = Some("par");
                } else if LINE_CLASSES.contains(&class.as_str()) {
                    if let Some(l) = line.take() {
                        if !l.words.is_empty() {
                            page.lines.push(l);
                        }
                    }
                    let baseline = props.get("baseline").and_then(|v| {
                        let n: Vec<f32> = v.iter().filter_map(|x| x.parse().ok()).collect();
                        (n.len() == 2).then(|| (n[0], n[1]))
                    });
                    line = Some(Line {
                        block,
                        par,
                        bbox: bbox_of(&props).unwrap_or_default(),
                        baseline,
                        words: Vec::new(),
                    });
                    role = Some("line");
                } else if class == "ocrx_word" {
                    let conf = props
                        .get("x_wconf")
                        .and_then(|v| v.first())
                        .and_then(|x| x.parse::<f32>().ok())
                        .unwrap_or(0.0);
                    word = Some(Word {
                        text: String::new(),
                        conf,
                        bbox: bbox_of(&props).unwrap_or_default(),
                    });
                    role = Some("word");
                }
                if empty {
                    if role == Some("word") {
                        word = None;
                    }
                } else {
                    stack.push(role);
                }
            }
            Event::Text(e) => {
                if let Some(w) = word.as_mut() {
                    w.text.push_str(&e.xml_content(XmlVersion::Implicit1_0));
                }
            }
            Event::GeneralRef(e) => {
                if let Some(w) = word.as_mut() {
                    if let Ok(Some(c)) = e.resolve_char_ref() {
                        w.text.push(c);
                    } else {
                        match e.xml_content(XmlVersion::Implicit1_0).as_ref() {
                            "amp" => w.text.push('&'),
                            "lt" => w.text.push('<'),
                            "gt" => w.text.push('>'),
                            "quot" => w.text.push('"'),
                            "apos" => w.text.push('\''),
                            _ => {}
                        }
                    }
                }
            }
            Event::End(_) => match stack.pop().flatten() {
                Some("word") => {
                    if let Some(mut w) = word.take() {
                        w.text = w.text.trim().to_string();
                        if !w.text.is_empty() {
                            match line.as_mut() {
                                Some(l) => l.words.push(w),
                                None => {
                                    line = Some(Line {
                                        block,
                                        par,
                                        bbox: w.bbox,
                                        baseline: None,
                                        words: vec![w],
                                    })
                                }
                            }
                        }
                    }
                }
                Some("line") => {
                    if let Some(l) = line.take() {
                        if !l.words.is_empty() {
                            page.lines.push(l);
                        }
                    }
                }
                _ => {}
            },
            Event::Eof => break,
            _ => {}
        }
    }
    if let Some(l) = line.take() {
        if !l.words.is_empty() {
            page.lines.push(l);
        }
    }
    for l in &mut page.lines {
        if l.bbox == BBox::default() {
            l.bbox = l
                .words
                .iter()
                .map(|w| w.bbox)
                .reduce(BBox::union)
                .unwrap_or_default();
        }
    }
    Ok(page)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TSV: &str = "level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\tleft\ttop\twidth\theight\tconf\ttext
1\t1\t0\t0\t0\t0\t0\t0\t900\t200\t-1\t
2\t1\t1\t0\t0\t0\t23\t38\t349\t28\t-1\t
3\t1\t1\t1\t0\t0\t23\t38\t349\t28\t-1\t
4\t1\t1\t1\t1\t0\t23\t38\t349\t28\t-1\t
5\t1\t1\t1\t1\t1\t23\t38\t67\t22\t96.392990\tHello
5\t1\t1\t1\t1\t2\t101\t38\t74\t22\t93.271446\twörld
5\t1\t1\t1\t1\t3\t189\t39\t19\t21\t91.570320\t&
5\t1\t1\t1\t1\t4\t221\t40\t87\t26\t-1\t 
4\t1\t1\t1\t2\t0\t23\t70\t349\t28\t-1\t
5\t1\t1\t1\t2\t1\t23\t70\t67\t22\t40.5\tnext
2\t1\t2\t0\t0\t0\t21\t108\t410\t22\t-1\t
3\t1\t2\t1\t0\t0\t21\t108\t410\t22\t-1\t
4\t1\t2\t1\t1\t0\t21\t108\t410\t22\t-1\t
5\t1\t2\t1\t1\t1\t21\t108\t93\t22\t96.174034\tZweite
5\t1\t2\t1\t1\t2\t310\t109\t121\t21\t51.543522\t1’234.50
";

    const HOCR: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE html PUBLIC "-//W3C//DTD XHTML 1.0 Transitional//EN"
    "http://www.w3.org/TR/xhtml1/DTD/xhtml1-transitional.dtd">
<html xmlns="http://www.w3.org/1999/xhtml" xml:lang="en" lang="en">
 <head><title></title><meta name='ocr-system' content='tesseract 5.3.4' /></head>
 <body>
  <div class='ocr_page' id='page_1' title='image "t1.png"; bbox 0 0 900 200; ppageno 0; scan_res 70 70'>
   <div class='ocr_carea' id='block_1_1' title="bbox 23 38 372 66">
    <p class='ocr_par' id='par_1_1' lang='eng' title="bbox 23 38 372 66">
     <span class='ocr_line' id='line_1_1' title="bbox 23 38 372 66; baseline 0.01 -6; x_size 28; x_descenders 6; x_ascenders 6">
      <span class='ocrx_word' id='word_1_1' title='bbox 23 38 90 60; x_wconf 96'>Hello</span>
      <span class='ocrx_word' id='word_1_2' title='bbox 101 38 175 60; x_wconf 93'><strong>w&#246;rld</strong></span>
      <span class='ocrx_word' id='word_1_3' title='bbox 189 39 208 60; x_wconf 91'>&amp;</span>
      <span class='ocrx_word' id='word_1_4' title='bbox 221 40 308 66; x_wconf 92'>&lt;tag&gt;</span>
     </span>
     <span class='ocr_header' id='line_1_2' title="bbox 23 70 372 98; baseline 0 0">
      <span class='ocrx_word' id='word_1_5' title='bbox 23 70 90 92; x_wconf 40'>next</span>
     </span>
    </p>
   </div>
   <div class='ocr_carea' id='block_1_2' title="bbox 21 108 431 130">
    <p class='ocr_par' id='par_1_2' lang='deu' title="bbox 21 108 431 130">
     <span class='ocr_line' id='line_1_3' title="bbox 21 108 431 130; baseline 0 0">
      <span class='ocrx_word' id='word_1_6' title='bbox 21 108 114 130; x_wconf 96'>Zweite</span>
      <span class='ocrx_word' id='word_1_7' title='bbox 310 109 431 130; x_wconf 51'>1’234.50</span>
     </span>
    </p>
   </div>
  </div>
 </body>
</html>"#;

    #[test]
    fn tsv_words_lines_and_confidence() {
        let p = parse_tsv(TSV).unwrap();
        assert_eq!((p.width, p.height), (900, 200));
        assert_eq!(p.lines.len(), 3);
        assert_eq!(p.word_count(), 6);
        assert_eq!(p.lines[0].words[1].text, "wörld");
        assert_eq!(
            p.lines[0].words[0].bbox,
            BBox {
                x0: 23,
                y0: 38,
                x1: 90,
                y1: 60
            }
        );
        assert!((p.lines[0].words[0].conf - 96.39299).abs() < 1e-3);
        assert_eq!(p.text(), "Hello wörld &\nnext\n\nZweite 1’234.50");
        let m = p.mean_conf().unwrap();
        assert!(
            (m - (96.392_99 + 93.271_45 + 91.570_32 + 40.5 + 96.174_03 + 51.543_52) / 6.0).abs()
                < 1e-3
        );
        assert_eq!(p.low_conf_count(60.0), 2);
    }

    #[test]
    fn tsv_rejects_garbage() {
        assert_eq!(parse_tsv("1\t2\tx").unwrap_err().code, "ocr_output");
        assert_eq!(
            parse_tsv("5\t1\t1\t1\t1\t1\ta\t1\t1\t1\t9\tx")
                .unwrap_err()
                .code,
            "ocr_output"
        );
        assert_eq!(parse_tsv("").unwrap().word_count(), 0);
    }

    #[test]
    fn hocr_words_entities_baseline() {
        let p = parse_hocr(HOCR).unwrap();
        assert_eq!((p.width, p.height), (900, 200));
        assert_eq!(p.lines.len(), 3);
        let w: Vec<&str> = p.words().map(|w| w.text.as_str()).collect();
        assert_eq!(
            w,
            ["Hello", "wörld", "&", "<tag>", "next", "Zweite", "1’234.50"]
        );
        assert_eq!(p.lines[0].baseline, Some((0.01, -6.0)));
        assert_eq!(
            p.lines[0].words[3].bbox,
            BBox {
                x0: 221,
                y0: 40,
                x1: 308,
                y1: 66
            }
        );
        assert_eq!(p.lines[2].words[1].conf, 51.0);
        assert_eq!(p.lines[1].block, 1);
        assert_eq!(p.lines[2].block, 2);
        assert_eq!(p.text(), "Hello wörld & <tag>\nnext\n\nZweite 1’234.50");
    }

    #[test]
    fn edits_replace_and_delete_words() {
        let p = parse_hocr(HOCR).unwrap();
        let mut e = BTreeMap::new();
        e.insert(1, "world".to_string());
        e.insert(3, String::new());
        e.insert(4, "Next".to_string());
        assert_eq!(p.text_with(&e), "Hello world &\nNext\n\nZweite 1’234.50");
    }

    #[test]
    fn hocr_rejects_broken_markup() {
        assert!(parse_hocr("<div class='ocr_page' title='bbox 0 0 1 1'><span class=").is_err());
    }
}
