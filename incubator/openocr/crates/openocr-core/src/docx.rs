use crate::export::{self, ExportPage};
use crate::store::DocRow;
use crate::{iso, now_ms, Error, Result};
use quick_xml::escape::escape;
use std::io::{Cursor, Write};
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

const HEAD: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const CONTENT_TYPES: &str = "<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/><Override PartName=\"/word/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml\"/><Override PartName=\"/word/settings.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml\"/><Override PartName=\"/docProps/core.xml\" ContentType=\"application/vnd.openxmlformats-package.core-properties+xml\"/></Types>";

fn xml_text(s: &str) -> String {
    let clean: String = s
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '\u{FFFE}' | '\u{FFFF}'))
        .collect();
    escape(clean.as_str()).into_owned()
}

// BCP 47 tag of a Tesseract language
pub fn language(code: &str) -> Option<&'static str> {
    Some(match code {
        "eng" => "en-GB",
        "deu" | "deu_frak" | "deu_latf" | "frk" => "de-CH",
        "fra" => "fr-FR",
        "ita" | "ita_old" => "it-IT",
        "spa" | "spa_old" => "es-ES",
        "por" => "pt-PT",
        "nld" => "nl-NL",
        "pol" => "pl-PL",
        "ces" => "cs-CZ",
        "slk" => "sk-SK",
        "slv" => "sl-SI",
        "hrv" => "hr-HR",
        "hun" => "hu-HU",
        "ron" => "ro-RO",
        "bul" => "bg-BG",
        "ell" => "el-GR",
        "tur" => "tr-TR",
        "dan" => "da-DK",
        "swe" => "sv-SE",
        "nor" => "nb-NO",
        "fin" => "fi-FI",
        "est" => "et-EE",
        "lav" => "lv-LV",
        "lit" => "lt-LT",
        "rus" => "ru-RU",
        "ukr" => "uk-UA",
        "jpn" | "jpn_vert" => "ja-JP",
        "kor" | "kor_vert" => "ko-KR",
        "chi_sim" | "chi_sim_vert" => "zh-CN",
        "chi_tra" | "chi_tra_vert" => "zh-TW",
        "ara" => "ar-SA",
        "heb" => "he-IL",
        _ => return None,
    })
}

fn lang_element(tag: &str) -> String {
    let extra = match &tag[..2] {
        "ja" | "ko" | "zh" => format!(" w:eastAsia=\"{tag}\""),
        "ar" | "he" => format!(" w:bidi=\"{tag}\""),
        _ => String::new(),
    };
    format!("<w:lang w:val=\"{tag}\"{extra}/>")
}

pub fn paragraphs(p: &ExportPage) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut prev: Option<(u32, u32)> = None;
    let mut idx = 0;
    for l in p.ocr.iter().flat_map(|o| &o.lines) {
        let mut parts = Vec::new();
        for w in &l.words {
            let t = p.row.edits.get(&idx).unwrap_or(&w.text);
            if !t.is_empty() {
                parts.push(t.as_str());
            }
            idx += 1;
        }
        if parts.is_empty() {
            continue;
        }
        let line = parts.join(" ");
        match out.last_mut() {
            Some(last) if prev == Some((l.block, l.par)) => {
                last.push(' ');
                last.push_str(&line);
            }
            _ => out.push(line),
        }
        prev = Some((l.block, l.par));
    }
    out
}

fn document_xml(pages: &[ExportPage]) -> String {
    let mut s = format!("{HEAD}<w:document xmlns:w=\"{W}\"><w:body>");
    for (i, p) in pages.iter().enumerate() {
        let mut paras = paragraphs(p);
        if paras.is_empty() {
            paras.push(String::new());
        }
        for (k, text) in paras.iter().enumerate() {
            s.push_str("<w:p>");
            if i > 0 && k == 0 {
                s.push_str("<w:pPr><w:pageBreakBefore/></w:pPr>");
            }
            if !text.is_empty() {
                s.push_str("<w:r><w:t xml:space=\"preserve\">");
                s.push_str(&xml_text(text));
                s.push_str("</w:t></w:r>");
            }
            s.push_str("</w:p>");
        }
    }
    s.push_str("<w:sectPr><w:pgSz w:w=\"11906\" w:h=\"16838\"/><w:pgMar w:top=\"1417\" w:right=\"1417\" w:bottom=\"1417\" w:left=\"1417\" w:header=\"708\" w:footer=\"708\" w:gutter=\"0\"/></w:sectPr></w:body></w:document>");
    s
}

pub fn write(doc: &DocRow, pages: &[ExportPage]) -> Result<Vec<u8>> {
    let tag = doc.options.langs.iter().find_map(|l| language(l));
    let styles = format!(
        "{HEAD}<w:styles xmlns:w=\"{W}\"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii=\"Calibri\" w:hAnsi=\"Calibri\" w:cs=\"Calibri\"/><w:sz w:val=\"22\"/><w:szCs w:val=\"22\"/>{}</w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after=\"160\" w:line=\"259\" w:lineRule=\"auto\"/></w:pPr></w:pPrDefault></w:docDefaults><w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/><w:qFormat/></w:style></w:styles>",
        tag.map(lang_element).unwrap_or_default()
    );
    let created = iso(now_ms());
    let core = format!(
        "{HEAD}<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:dcterms=\"http://purl.org/dc/terms/\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\"><dc:title>{}</dc:title>{}<dcterms:created xsi:type=\"dcterms:W3CDTF\">{created}</dcterms:created></cp:coreProperties>",
        xml_text(&export::stem(&doc.name)),
        tag.map(|t| format!("<dc:language>{t}</dc:language>")).unwrap_or_default()
    );
    let parts = [
        ("[Content_Types].xml", format!("{HEAD}{CONTENT_TYPES}")),
        ("_rels/.rels", format!("{HEAD}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{REL}/officeDocument\" Target=\"word/document.xml\"/><Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties\" Target=\"docProps/core.xml\"/></Relationships>")),
        ("word/document.xml", document_xml(pages)),
        ("word/_rels/document.xml.rels", format!("{HEAD}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{REL}/styles\" Target=\"styles.xml\"/><Relationship Id=\"rId2\" Type=\"{REL}/settings\" Target=\"settings.xml\"/></Relationships>")),
        ("word/styles.xml", styles),
        ("word/settings.xml", format!("{HEAD}<w:settings xmlns:w=\"{W}\"><w:compat><w:compatSetting w:name=\"compatibilityMode\" w:uri=\"http://schemas.microsoft.com/office/word\" w:val=\"15\"/></w:compat></w:settings>")),
        ("docProps/core.xml", core),
    ];
    let failed = |e: String| Error::new("export_failed", e.clone()).with("detail", e);
    let mut z = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, body) in &parts {
        z.start_file(*name, SimpleFileOptions::default())
            .map_err(|e| failed(e.to_string()))?;
        z.write_all(body.as_bytes())
            .map_err(|e| failed(e.to_string()))?;
    }
    z.finish()
        .map(Cursor::into_inner)
        .map_err(|e| failed(e.to_string()))
}
