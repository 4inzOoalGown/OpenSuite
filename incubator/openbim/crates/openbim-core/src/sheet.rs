use crate::service::Error;
use serde_json::json;
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use zip::write::SimpleFileOptions;

#[derive(Debug, Clone, PartialEq)]
pub enum Cell {
    Text(String),
    Num(f64),
}

impl From<&str> for Cell {
    fn from(s: &str) -> Cell {
        Cell::Text(s.to_string())
    }
}
impl From<String> for Cell {
    fn from(s: String) -> Cell {
        Cell::Text(s)
    }
}
impl From<usize> for Cell {
    fn from(n: usize) -> Cell {
        Cell::Num(n as f64)
    }
}

#[derive(Debug, Clone, Default)]
pub struct Table {
    pub name: String,
    pub headers: Vec<String>,
    pub rows: Vec<Vec<Cell>>,
}

pub fn round6(v: f64) -> f64 {
    let r = (v * 1e6).round() / 1e6;
    if r.is_finite() {
        r + 0.0
    } else {
        v
    }
}

fn cell_text(c: &Cell) -> String {
    match c {
        Cell::Text(s) => s.clone(),
        Cell::Num(v) if v.is_finite() => format!("{v}"),
        Cell::Num(_) => String::new(),
    }
}

fn xerr(e: impl std::fmt::Display) -> Error {
    Error::new("xlsx", e.to_string(), json!({}))
}

const MAX_ROWS: usize = 1_048_575;
const MAX_TEXT: usize = 32_000;

pub fn with_extension(path: &Path, ext: &str) -> PathBuf {
    match path.extension() {
        Some(e) if e.eq_ignore_ascii_case(ext) => path.to_path_buf(),
        _ => {
            let mut s = path.as_os_str().to_os_string();
            s.push(".");
            s.push(ext);
            PathBuf::from(s)
        }
    }
}

pub fn write_new(path: &Path, bytes: &[u8]) -> Result<(), Error> {
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::AlreadyExists {
                Error::new(
                    "file_exists",
                    format!("{} already exists", path.display()),
                    json!({ "path": path.display().to_string() }),
                )
            } else {
                Error::io(path, e)
            }
        })?;
    if let Err(e) = f.write_all(bytes).and_then(|_| f.sync_all()) {
        drop(f);
        let _ = std::fs::remove_file(path);
        return Err(Error::io(path, e));
    }
    Ok(())
}

pub fn csv(table: &Table, delim: char) -> String {
    let esc = |s: &str| {
        let s = if s.starts_with(['=', '+', '-', '@', '\t', '\r'])
            && s.len() > 1
            && !s[1..].chars().all(|c| c.is_ascii_digit() || c == '.')
        {
            format!("'{s}")
        } else {
            s.to_string()
        };
        if s.contains(delim) || s.contains('"') || s.contains('\n') || s.contains('\r') {
            format!("\"{}\"", s.replace('"', "\"\""))
        } else {
            s
        }
    };
    let mut out = String::from("\u{feff}");
    let line = |cells: Vec<String>| {
        cells
            .iter()
            .map(|c| esc(c))
            .collect::<Vec<_>>()
            .join(&delim.to_string())
    };
    out.push_str(&line(table.headers.clone()));
    out.push_str("\r\n");
    for r in &table.rows {
        out.push_str(&line(r.iter().map(cell_text).collect()));
        out.push_str("\r\n");
    }
    out
}

fn col(mut i: usize) -> String {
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
    for c in s.chars().take(MAX_TEXT) {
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

pub fn xlsx(tables: &[Table]) -> Result<Vec<u8>, Error> {
    if tables.iter().any(|t| t.rows.len() > MAX_ROWS) {
        return Err(xerr("too many rows for one sheet"));
    }
    let mut used = Vec::new();
    let names: Vec<String> = tables
        .iter()
        .map(|t| sheet_name(&t.name, &mut used))
        .collect();
    let mut buf = Cursor::new(Vec::new());
    {
        let mut z = zip::ZipWriter::new(&mut buf);
        let o = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        let mut put = |name: &str, body: &str| -> Result<(), Error> {
            z.start_file(name, o).map_err(xerr)?;
            z.write_all(body.as_bytes()).map_err(xerr)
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
        z.finish().map_err(xerr)?;
    }
    Ok(buf.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table() -> Table {
        Table {
            name: "A: [B]".into(),
            headers: vec!["Tag".into(), "Länge; m".into()],
            rows: vec![
                vec!["=HYPERLINK(\"x\")".into(), Cell::Num(12.5)],
                vec!["x\u{1}y <&>".into(), Cell::Num(f64::NAN)],
            ],
        }
    }

    #[test]
    fn column_letters() {
        assert_eq!(col(0), "A");
        assert_eq!(col(26), "AA");
        assert_eq!(col(702), "AAA");
    }

    #[test]
    fn csv_quotes_and_neutralises_formulas() {
        let s = csv(&table(), ';');
        assert!(s.starts_with("\u{feff}Tag;\"Länge; m\"\r\n"), "{s}");
        assert!(s.contains("\"'=HYPERLINK(\"\"x\"\")\";12.5\r\n"), "{s}");
    }

    #[test]
    fn xlsx_has_escaped_sheets() {
        let b = xlsx(&[table(), table()]).unwrap();
        let mut z = zip::ZipArchive::new(Cursor::new(b)).unwrap();
        let mut get = |n: &str| {
            let mut s = String::new();
            std::io::Read::read_to_string(&mut z.by_name(n).unwrap(), &mut s).unwrap();
            s
        };
        let wb = get("xl/workbook.xml");
        assert!(
            wb.contains("name=\"A B\"") && wb.contains("name=\"A B 2\""),
            "{wb}"
        );
        let s = get("xl/worksheets/sheet2.xml");
        assert!(s.contains("xy &lt;&amp;&gt;") && !s.contains("NaN"), "{s}");
        crate::bcf::parse_xml(s.as_bytes()).unwrap();
        crate::bcf::parse_xml(wb.as_bytes()).unwrap();
    }

    #[test]
    fn existing_files_are_never_replaced() {
        let d = tempfile::tempdir().unwrap();
        let p = with_extension(&d.path().join("a.b"), "csv");
        assert!(p.ends_with("a.b.csv"));
        write_new(&p, b"one").unwrap();
        assert_eq!(write_new(&p, b"two").unwrap_err().code, "file_exists");
        assert_eq!(std::fs::read(&p).unwrap(), b"one");
    }
}
