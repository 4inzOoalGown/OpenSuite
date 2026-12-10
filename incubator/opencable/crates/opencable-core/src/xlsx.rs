use crate::reports::{Cell, Table};
use crate::{Error, Result};
use std::io::{Cursor, Read, Write};
use zip::write::SimpleFileOptions;

pub fn col(mut i: usize) -> String {
    let mut s = Vec::new();
    loop {
        s.push(b'A' + (i % 26) as u8);
        if i < 26 {
            break;
        }
        i = i / 26 - 1;
    }
    s.reverse();
    String::from_utf8(s).unwrap_or_default()
}

fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\t' | '\n' | '\r' => o.push(c),
            c if (c as u32) < 0x20 || c == '\u{fffe}' || c == '\u{ffff}' => {}
            c => o.push(c),
        }
    }
    o
}

fn sheet_name(s: &str, used: &mut Vec<String>) -> String {
    let mut n: String = s
        .chars()
        .filter(|c| !matches!(c, '[' | ']' | ':' | '*' | '?' | '/' | '\\'))
        .take(31)
        .collect();
    if n.trim().is_empty() {
        n = format!("Sheet{}", used.len() + 1);
    }
    let base = n.clone();
    let mut k = 2;
    while used.iter().any(|u| u.eq_ignore_ascii_case(&n)) {
        n = format!("{} {k}", base.chars().take(28).collect::<String>());
        k += 1;
    }
    used.push(n.clone());
    n
}

fn sheet_xml(t: &Table) -> String {
    let ncols = t
        .headers
        .len()
        .max(t.rows.iter().map(|r| r.len()).max().unwrap_or(0))
        .max(1);
    let mut widths = vec![8usize; ncols];
    for (i, h) in t.headers.iter().enumerate() {
        widths[i] = widths[i].max(h.chars().count() + 2);
    }
    for r in &t.rows {
        for (i, c) in r.iter().enumerate() {
            let w = match c {
                Cell::Text(s) => s.chars().count(),
                Cell::Num(v) => format!("{v}").len(),
            };
            widths[i] = widths[i].max(w.min(60) + 2);
        }
    }
    let mut s = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetViews><sheetView workbookViewId=\"0\"><pane ySplit=\"1\" topLeftCell=\"A2\" activePane=\"bottomLeft\" state=\"frozen\"/></sheetView></sheetViews><cols>");
    for (i, w) in widths.iter().enumerate() {
        s.push_str(&format!(
            "<col min=\"{0}\" max=\"{0}\" width=\"{w}\" customWidth=\"1\"/>",
            i + 1
        ));
    }
    s.push_str("</cols><sheetData><row r=\"1\">");
    for (i, h) in t.headers.iter().enumerate() {
        s.push_str(&format!(
            "<c r=\"{}1\" t=\"inlineStr\" s=\"1\"><is><t>{}</t></is></c>",
            col(i),
            esc(h)
        ));
    }
    s.push_str("</row>");
    for (ri, r) in t.rows.iter().enumerate() {
        let rn = ri + 2;
        s.push_str(&format!("<row r=\"{rn}\">"));
        for (i, c) in r.iter().enumerate() {
            match c {
                Cell::Text(x) if x.is_empty() => {}
                Cell::Text(x) => s.push_str(&format!(
                    "<c r=\"{}{rn}\" t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>",
                    col(i),
                    esc(x)
                )),
                Cell::Num(v) if v.is_finite() => {
                    s.push_str(&format!("<c r=\"{}{rn}\" s=\"2\"><v>{v}</v></c>", col(i)))
                }
                Cell::Num(_) => {}
            }
        }
        s.push_str("</row>");
    }
    s.push_str("</sheetData>");
    if !t.rows.is_empty() {
        s.push_str(&format!(
            "<autoFilter ref=\"A1:{}{}\"/>",
            col(ncols - 1),
            t.rows.len() + 1
        ));
    }
    s.push_str("</worksheet>");
    s
}

pub fn write(tables: &[Table]) -> Result<Vec<u8>> {
    let mut used = Vec::new();
    let names: Vec<String> = tables
        .iter()
        .map(|t| sheet_name(&t.name, &mut used))
        .collect();
    let mut buf = Cursor::new(Vec::new());
    {
        let mut z = zip::ZipWriter::new(&mut buf);
        let o = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        let mut put = |name: &str, body: &str| -> Result<()> {
            z.start_file(name, o)
                .map_err(|e| Error::new("xlsx", e.to_string()))?;
            z.write_all(body.as_bytes())
                .map_err(|e| Error::new("xlsx", e.to_string()))
        };
        let mut ct = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/><Override PartName=\"/xl/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml\"/>");
        for i in 0..tables.len() {
            ct.push_str(&format!("<Override PartName=\"/xl/worksheets/sheet{}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>", i + 1));
        }
        ct.push_str("</Types>");
        put("[Content_Types].xml", &ct)?;
        put("_rels/.rels", "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"xl/workbook.xml\"/></Relationships>")?;
        let mut wb = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><sheets>");
        let mut rels = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">");
        for (i, n) in names.iter().enumerate() {
            wb.push_str(&format!(
                "<sheet name=\"{}\" sheetId=\"{}\" r:id=\"rId{}\"/>",
                esc(n),
                i + 1,
                i + 1
            ));
            rels.push_str(&format!("<Relationship Id=\"rId{}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet{}.xml\"/>", i + 1, i + 1));
        }
        wb.push_str("</sheets>");
        let defined: Vec<String> = tables
            .iter()
            .enumerate()
            .filter(|(_, t)| !t.rows.is_empty())
            .map(|(i, t)| {
                let nc = t.headers.len().max(1);
                format!(
                    "<definedName name=\"_xlnm._FilterDatabase\" localSheetId=\"{i}\" hidden=\"1\">'{}'!$A$1:${}${}</definedName>",
                    esc(&names[i].replace('\'', "''")),
                    col(nc - 1),
                    t.rows.len() + 1
                )
            })
            .collect();
        if !defined.is_empty() {
            wb.push_str("<definedNames>");
            wb.push_str(&defined.concat());
            wb.push_str("</definedNames>");
        }
        wb.push_str("</workbook>");
        rels.push_str(&format!("<Relationship Id=\"rId{}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/></Relationships>", tables.len() + 1));
        put("xl/workbook.xml", &wb)?;
        put("xl/_rels/workbook.xml.rels", &rels)?;
        put("xl/styles.xml", "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<styleSheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><fonts count=\"2\"><font><sz val=\"11\"/><name val=\"Calibri\"/></font><font><b/><sz val=\"11\"/><name val=\"Calibri\"/></font></fonts><fills count=\"2\"><fill><patternFill patternType=\"none\"/></fill><fill><patternFill patternType=\"gray125\"/></fill></fills><borders count=\"1\"><border><left/><right/><top/><bottom/><diagonal/></border></borders><cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs><cellXfs count=\"3\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\"/><xf numFmtId=\"0\" fontId=\"1\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyFont=\"1\"/><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\"/></cellXfs><cellStyles count=\"1\"><cellStyle name=\"Normal\" xfId=\"0\" builtinId=\"0\"/></cellStyles></styleSheet>")?;
        for (i, t) in tables.iter().enumerate() {
            put(&format!("xl/worksheets/sheet{}.xml", i + 1), &sheet_xml(t))?;
        }
        z.finish().map_err(|e| Error::new("xlsx", e.to_string()))?;
    }
    Ok(buf.into_inner())
}

fn unesc(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

fn attr(tag: &str, name: &str) -> Option<String> {
    let key = format!(" {name}=\"");
    let i = tag.find(&key)? + key.len();
    let j = tag[i..].find('"')?;
    Some(unesc(&tag[i..i + j]))
}

fn elements<'a>(xml: &'a str, name: &str) -> Vec<(&'a str, &'a str)> {
    let mut out = Vec::new();
    let open = format!("<{name}");
    let close = format!("</{name}>");
    let mut rest = xml;
    while let Some(i) = rest.find(&open) {
        let after = &rest[i + open.len()..];
        if !after.starts_with([' ', '>', '/']) {
            rest = after;
            continue;
        }
        let Some(gt) = after.find('>') else { break };
        let head = &after[..gt];
        if head.ends_with('/') {
            out.push((head, ""));
            rest = &after[gt + 1..];
            continue;
        }
        let body_start = &after[gt + 1..];
        let Some(end) = body_start.find(&close) else {
            break;
        };
        out.push((head, &body_start[..end]));
        rest = &body_start[end + close.len()..];
    }
    out
}

fn col_index(r: &str) -> usize {
    let mut n = 0usize;
    for b in r.bytes().take_while(|b| b.is_ascii_alphabetic()) {
        n = n * 26 + (b.to_ascii_uppercase() - b'A' + 1) as usize;
    }
    n.saturating_sub(1)
}

pub type Sheet = (String, Vec<Vec<String>>);

pub fn read(bytes: &[u8]) -> Result<Vec<Sheet>> {
    let mut z =
        zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| Error::new("xlsx", e.to_string()))?;
    let mut get = |name: &str| -> Result<String> {
        let mut f = z
            .by_name(name)
            .map_err(|e| Error::new("xlsx", format!("{name}: {e}")))?;
        let mut s = String::new();
        f.read_to_string(&mut s)
            .map_err(|e| Error::new("xlsx", e.to_string()))?;
        Ok(s)
    };
    let wb = get("xl/workbook.xml")?;
    let rels = get("xl/_rels/workbook.xml.rels")?;
    let shared: Vec<String> = get("xl/sharedStrings.xml")
        .map(|s| {
            elements(&s, "si")
                .into_iter()
                .map(|(_, b)| {
                    elements(b, "t")
                        .into_iter()
                        .map(|(_, t)| unesc(t))
                        .collect::<String>()
                })
                .collect()
        })
        .unwrap_or_default();
    let mut out = Vec::new();
    for (head, _) in elements(&wb, "sheet") {
        let name = attr(head, "name").unwrap_or_default();
        let rid = attr(head, "r:id").unwrap_or_default();
        let target = elements(&rels, "Relationship")
            .into_iter()
            .find(|(h, _)| attr(h, "Id").as_deref() == Some(rid.as_str()))
            .and_then(|(h, _)| attr(h, "Target"))
            .ok_or_else(|| Error::new("xlsx", format!("no target for sheet {name}")))?;
        let path = if let Some(t) = target.strip_prefix('/') {
            t.to_string()
        } else {
            format!("xl/{target}")
        };
        let xml = get(&path)?;
        let mut rows = Vec::new();
        for (_, row) in elements(&xml, "row") {
            let mut cells: Vec<String> = Vec::new();
            for (h, body) in elements(row, "c") {
                let i = attr(h, "r").map(|r| col_index(&r)).unwrap_or(cells.len());
                let v = match attr(h, "t").as_deref() {
                    Some("inlineStr") => elements(body, "t")
                        .into_iter()
                        .map(|(_, t)| unesc(t))
                        .collect(),
                    Some("s") => elements(body, "v")
                        .first()
                        .and_then(|(_, v)| v.parse::<usize>().ok())
                        .and_then(|k| shared.get(k).cloned())
                        .unwrap_or_default(),
                    _ => elements(body, "v")
                        .first()
                        .map(|(_, v)| unesc(v))
                        .unwrap_or_default(),
                };
                if cells.len() <= i {
                    cells.resize(i + 1, String::new());
                }
                cells[i] = v;
            }
            rows.push(cells);
        }
        out.push((name, rows));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn column_letters() {
        assert_eq!(col(0), "A");
        assert_eq!(col(25), "Z");
        assert_eq!(col(26), "AA");
        assert_eq!(col(701), "ZZ");
        assert_eq!(col(702), "AAA");
        assert_eq!(col_index("AB12"), 27);
    }

    #[test]
    fn round_trip_with_own_reader() {
        let t = Table {
            name: "Kabel: [Liste]".into(),
            headers: vec!["Tag".into(), "Länge m".into()],
            rows: vec![
                vec![Cell::Text("=HV01 <A&B>".into()), Cell::Num(12.5)],
                vec![Cell::Text("x\u{1}y".into()), Cell::Num(3.0)],
            ],
        };
        let b = write(&[t.clone(), t]).unwrap();
        let s = read(&b).unwrap();
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].0, "Kabel Liste");
        assert_eq!(s[1].0, "Kabel Liste 2");
        assert_eq!(s[0].1[0], vec!["Tag", "Länge m"]);
        assert_eq!(s[0].1[1], vec!["=HV01 <A&B>", "12.5"]);
        assert_eq!(s[0].1[2], vec!["xy", "3"]);
    }
}
