use crate::media::{decode, sha256_hex};
use crate::{err, now};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};

pub const MAX_PDF_BYTES: usize = 50 * 1024 * 1024;
pub const MAX_PAGE_CHARS: usize = 200_000;

pub fn extract_pages(bytes: &[u8]) -> Result<Vec<String>, String> {
    if !bytes.starts_with(b"%PDF-") {
        return Err("the file is not a PDF".into());
    }
    let r = std::panic::catch_unwind(|| pdf_extract::extract_text_from_mem_by_pages(bytes));
    match r {
        Ok(Ok(pages)) => Ok(pages),
        Ok(Err(e)) => Err(format!("cannot read the PDF: {e}")),
        Err(_) => Err("cannot read the PDF: the text extractor failed on this file".into()),
    }
}

fn clean(t: &str) -> String {
    let lines: Vec<String> = t
        .lines()
        .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect();
    let mut out = String::new();
    let mut blank = 0;
    for l in lines {
        if l.is_empty() {
            blank += 1;
            continue;
        }
        if !out.is_empty() {
            out.push_str(if blank > 0 { "\n\n" } else { "\n" });
        }
        blank = 0;
        out.push_str(&l);
    }
    out.chars().take(MAX_PAGE_CHARS).collect()
}

pub fn import(
    c: &mut Connection,
    name: &str,
    b64: &str,
    title: Option<&str>,
) -> Result<Value, String> {
    let bytes = decode(b64, MAX_PDF_BYTES, "PDF")?;
    let sha = sha256_hex(&bytes);
    let existing: Option<i64> = c
        .query_row("SELECT id FROM documents WHERE sha256 = ?1", [&sha], |r| {
            r.get(0)
        })
        .optional()
        .map_err(err)?;
    if let Some(id) = existing {
        let mut v = get(c, id)?;
        v["existing"] = json!(true);
        return Ok(v);
    }
    let pages = extract_pages(&bytes)?;
    if pages.is_empty() {
        return Err("the PDF has no pages".into());
    }
    let file_name: String = name.chars().filter(|c| !c.is_control()).take(200).collect();
    let title = title
        .map(|t| t.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| {
            file_name
                .rsplit_once('.')
                .map(|(a, _)| a.to_string())
                .unwrap_or_else(|| file_name.clone())
        });
    let title: String = title.chars().take(200).collect();
    let tx = c.transaction().map_err(err)?;
    tx.execute(
        "INSERT INTO documents(sha256, title, file_name, pages, size, imported) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![sha, title, file_name, pages.len() as i64, bytes.len() as i64, now()],
    )
    .map_err(err)?;
    let id = tx.last_insert_rowid();
    for (i, p) in pages.iter().enumerate() {
        tx.execute(
            "INSERT INTO document_pages(document_id, page, text) VALUES (?1, ?2, ?3)",
            params![id, i as i64 + 1, clean(p)],
        )
        .map_err(err)?;
    }
    tx.commit().map_err(err)?;
    let mut v = get(c, id)?;
    v["existing"] = json!(false);
    Ok(v)
}

pub fn get(c: &Connection, id: i64) -> Result<Value, String> {
    c.query_row(
        "SELECT d.id, d.sha256, d.title, d.file_name, d.pages, d.size, d.imported,
           (SELECT COUNT(*) FROM questions q WHERE q.ref_sha256 = d.sha256),
           (SELECT COUNT(*) FROM document_pages p WHERE p.document_id = d.id AND p.text <> '')
         FROM documents d WHERE d.id = ?1",
        [id],
        |r| {
            Ok(json!({
                "id": r.get::<_, i64>(0)?,
                "sha256": r.get::<_, String>(1)?,
                "title": r.get::<_, String>(2)?,
                "file_name": r.get::<_, String>(3)?,
                "pages": r.get::<_, i64>(4)?,
                "size": r.get::<_, i64>(5)?,
                "imported": r.get::<_, i64>(6)?,
                "questions": r.get::<_, i64>(7)?,
                "pages_with_text": r.get::<_, i64>(8)?,
            }))
        },
    )
    .optional()
    .map_err(err)?
    .ok_or_else(|| format!("document {id} does not exist"))
}

pub fn list(c: &Connection) -> Result<Value, String> {
    let ids: Vec<i64> = c
        .prepare("SELECT id FROM documents ORDER BY title COLLATE NOCASE, id")
        .map_err(err)?
        .query_map([], |r| r.get(0))
        .map_err(err)?
        .collect::<Result<_, _>>()
        .map_err(err)?;
    Ok(Value::Array(
        ids.into_iter()
            .map(|id| get(c, id))
            .collect::<Result<_, _>>()?,
    ))
}

pub fn page(c: &Connection, id: i64, page: i64) -> Result<Value, String> {
    let mut v = get(c, id)?;
    let text: Option<String> = c
        .query_row(
            "SELECT text FROM document_pages WHERE document_id = ?1 AND page = ?2",
            params![id, page],
            |r| r.get(0),
        )
        .optional()
        .map_err(err)?;
    v["page"] = json!(page);
    v["text"] = json!(text.ok_or_else(|| format!("page {page} does not exist"))?);
    Ok(v)
}

pub fn delete(c: &Connection, id: i64) -> Result<(), String> {
    let n = c
        .execute("DELETE FROM documents WHERE id = ?1", [id])
        .map_err(err)?;
    if n == 0 {
        return Err(format!("document {id} does not exist"));
    }
    Ok(())
}
