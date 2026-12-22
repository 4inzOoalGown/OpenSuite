use crate::ocr::OcrPage;
use crate::prep::{PrepOptions, PrepReport};
use crate::{now_ms, Error, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Mutex;

const SCHEMA: i64 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub tesseract_path: Option<String>,
    pub langs: Vec<String>,
    pub psm: u32,
    pub default_dpi: u32,
    pub low_conf: f32,
    pub prep: PrepOptions,
    pub page_timeout_s: u64,
    pub jpeg_quality: u8,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            tesseract_path: None,
            langs: vec!["eng".into()],
            psm: 3,
            default_dpi: 300,
            low_conf: 60.0,
            prep: PrepOptions::default(),
            page_timeout_s: 600,
            jpeg_quality: 85,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DocOptions {
    pub langs: Vec<String>,
    pub psm: u32,
    pub dpi: Option<u32>,
    pub prep: PrepOptions,
}

impl Default for DocOptions {
    fn default() -> Self {
        DocOptions {
            langs: vec!["eng".into()],
            psm: 3,
            dpi: None,
            prep: PrepOptions::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DocRow {
    pub id: i64,
    pub name: String,
    pub path: String,
    pub kind: String,
    pub size: i64,
    pub mtime: Option<i64>,
    pub page_count: i64,
    pub added_at: i64,
    pub status: String,
    pub error: Option<serde_json::Value>,
    pub options: DocOptions,
    pub started_at: Option<i64>,
    pub finished_at: Option<i64>,
    pub duration_ms: Option<i64>,
    pub engine: Option<String>,
    pub mean_conf: Option<f64>,
    pub words: i64,
    pub low_words: i64,
    pub pages_done: i64,
    pub edited_words: i64,
    pub clipboard: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PageRow {
    pub idx: i64,
    pub width: i64,
    pub height: i64,
    pub dpi: Option<f64>,
    pub dpi_source: Option<String>,
    pub unsupported: Option<String>,
    pub notes: Vec<String>,
    pub status: String,
    pub error: Option<serde_json::Value>,
    pub prep: Option<PrepReport>,
    pub mean_conf: Option<f64>,
    pub words: i64,
    pub low_words: i64,
    pub duration_ms: Option<i64>,
    pub edited_at: Option<i64>,
    pub edits: BTreeMap<usize, String>,
}

pub struct NewPage {
    pub width: u32,
    pub height: u32,
    pub dpi: Option<f32>,
    pub unsupported: Option<String>,
    pub notes: Vec<String>,
}

pub struct Store {
    conn: Mutex<Connection>,
}

const DOC_COLS: &str = "d.id, d.name, d.path, d.kind, d.size, d.mtime, d.page_count, d.added_at, d.status, d.error, d.options, d.started_at, d.finished_at, d.duration_ms, d.engine,
  (SELECT AVG(p.mean_conf) FROM pages p WHERE p.doc_id = d.id AND p.status = 'done'),
  (SELECT COALESCE(SUM(p.words), 0) FROM pages p WHERE p.doc_id = d.id),
  (SELECT COALESCE(SUM(p.low_words), 0) FROM pages p WHERE p.doc_id = d.id),
  (SELECT COUNT(*) FROM pages p WHERE p.doc_id = d.id AND p.status = 'done'),
  (SELECT COALESCE(SUM(json_array_length(json(COALESCE(p.edit_ids, '[]')))), 0) FROM pages p WHERE p.doc_id = d.id),
  EXISTS (SELECT 1 FROM clipboard_files f WHERE f.doc_id = d.id)";

fn doc_row(r: &rusqlite::Row) -> rusqlite::Result<DocRow> {
    let err: Option<String> = r.get(9)?;
    let opts: String = r.get(10)?;
    Ok(DocRow {
        id: r.get(0)?,
        name: r.get(1)?,
        path: r.get(2)?,
        kind: r.get(3)?,
        size: r.get(4)?,
        mtime: r.get(5)?,
        page_count: r.get(6)?,
        added_at: r.get(7)?,
        status: r.get(8)?,
        error: err.and_then(|e| serde_json::from_str(&e).ok()),
        options: serde_json::from_str(&opts).unwrap_or_default(),
        started_at: r.get(11)?,
        finished_at: r.get(12)?,
        duration_ms: r.get(13)?,
        engine: r.get(14)?,
        mean_conf: r.get(15)?,
        words: r.get(16)?,
        low_words: r.get(17)?,
        pages_done: r.get(18)?,
        edited_words: r.get(19)?,
        clipboard: r.get(20)?,
    })
}

impl Store {
    pub fn open(path: &Path) -> Result<Store> {
        static SETUP: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _setup = SETUP.lock().unwrap_or_else(|e| e.into_inner());
        let mut tries = 0;
        loop {
            match Self::open_unlocked(path) {
                Err(e) if tries < 50 && format!("{e:?}").contains("database is locked") => {
                    tries += 1;
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
                r => return r,
            }
        }
    }

    fn open_unlocked(path: &Path) -> Result<Store> {
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d).map_err(|e| Error::io(d, &e))?;
        }
        let conn = Connection::open(path)?;
        conn.busy_timeout(std::time::Duration::from_secs(10))?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON;
             CREATE TABLE IF NOT EXISTS meta(key TEXT PRIMARY KEY, value TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS documents(
               id INTEGER PRIMARY KEY, name TEXT NOT NULL, path TEXT NOT NULL, kind TEXT NOT NULL,
               size INTEGER NOT NULL, mtime INTEGER, page_count INTEGER NOT NULL, added_at INTEGER NOT NULL,
               status TEXT NOT NULL, error TEXT, options TEXT NOT NULL, queued_at INTEGER,
               started_at INTEGER, finished_at INTEGER, duration_ms INTEGER, engine TEXT);
             CREATE TABLE IF NOT EXISTS pages(
               doc_id INTEGER NOT NULL REFERENCES documents(id) ON DELETE CASCADE, idx INTEGER NOT NULL,
               width INTEGER NOT NULL, height INTEGER NOT NULL, dpi REAL, dpi_source TEXT, unsupported TEXT, notes TEXT,
               status TEXT NOT NULL, error TEXT, prep TEXT, ocr TEXT, text TEXT, edits TEXT, edit_ids TEXT,
               mean_conf REAL, words INTEGER NOT NULL DEFAULT 0, low_words INTEGER NOT NULL DEFAULT 0,
               duration_ms INTEGER, edited_at INTEGER, PRIMARY KEY(doc_id, idx));
             CREATE TABLE IF NOT EXISTS clipboard_files(
               doc_id INTEGER PRIMARY KEY REFERENCES documents(id) ON DELETE CASCADE);
             CREATE INDEX IF NOT EXISTS documents_status ON documents(status, queued_at);",
        )?;
        let v: Option<String> = conn
            .query_row("SELECT value FROM meta WHERE key = 'schema'", [], |r| {
                r.get(0)
            })
            .optional()?;
        match v.and_then(|v| v.parse::<i64>().ok()) {
            None => {
                conn.execute(
                    "INSERT OR REPLACE INTO meta(key, value) VALUES('schema', ?1)",
                    [SCHEMA.to_string()],
                )?;
            }
            Some(n) if n > SCHEMA => {
                return Err(Error::new(
                    "db_newer",
                    format!("{} was written by a newer OpenOCR", path.display()),
                )
                .with("path", path.display().to_string()));
            }
            _ => {}
        }
        conn.execute(
            "UPDATE documents SET status = 'interrupted', error = ?1 WHERE status = 'running'",
            [crate::Error::new(
                "interrupted",
                "recognition was interrupted when the app closed",
            )
            .to_json()],
        )?;
        Ok(Store {
            conn: Mutex::new(conn),
        })
    }

    fn c(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn settings(&self) -> Result<Settings> {
        let v: Option<String> = self
            .c()
            .query_row("SELECT value FROM meta WHERE key = 'settings'", [], |r| {
                r.get(0)
            })
            .optional()?;
        Ok(v.and_then(|v| serde_json::from_str(&v).ok())
            .unwrap_or_default())
    }

    pub fn save_settings(&self, s: &Settings) -> Result<()> {
        self.c().execute(
            "INSERT OR REPLACE INTO meta(key, value) VALUES('settings', ?1)",
            [serde_json::to_string(s).unwrap_or_default()],
        )?;
        Ok(())
    }

    pub fn find_same(&self, path: &str, size: i64, mtime: Option<i64>) -> Result<Option<i64>> {
        Ok(self
            .c()
            .query_row(
                "SELECT id FROM documents WHERE path = ?1 AND size = ?2 AND mtime IS ?3 ORDER BY id DESC LIMIT 1",
                params![path, size, mtime],
                |r| r.get(0),
            )
            .optional()?)
    }

    pub fn clipboard_documents(&self, size: i64) -> Result<Vec<(i64, String)>> {
        let c = self.c();
        let mut st = c.prepare(
            "SELECT d.id, d.path FROM documents d JOIN clipboard_files f ON f.doc_id = d.id WHERE d.size = ?1 ORDER BY d.id DESC",
        )?;
        let v = st
            .query_map([size], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(v)
    }

    pub fn path_in_use(&self, path: &str) -> Result<bool> {
        Ok(self.c().query_row(
            "SELECT EXISTS (SELECT 1 FROM documents WHERE path = ?1)",
            [path],
            |r| r.get(0),
        )?)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn add_document(
        &self,
        name: &str,
        path: &str,
        kind: &str,
        size: i64,
        mtime: Option<i64>,
        opts: &DocOptions,
        pages: &[NewPage],
        default_dpi: u32,
        clipboard: bool,
    ) -> Result<i64> {
        let mut c = self.c();
        let tx = c.transaction()?;
        tx.execute(
            "INSERT INTO documents(name, path, kind, size, mtime, page_count, added_at, status, options) VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, 'new', ?8)",
            params![name, path, kind, size, mtime, pages.len() as i64, now_ms(), serde_json::to_string(opts).unwrap_or_default()],
        )?;
        let id = tx.last_insert_rowid();
        if clipboard {
            tx.execute("INSERT INTO clipboard_files(doc_id) VALUES(?1)", [id])?;
        }
        for (i, p) in pages.iter().enumerate() {
            let (dpi, src) = match p.dpi {
                Some(d) => (d as f64, "file"),
                None => (default_dpi as f64, "assumed"),
            };
            tx.execute(
                "INSERT INTO pages(doc_id, idx, width, height, dpi, dpi_source, unsupported, notes, status) VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    id,
                    i as i64,
                    p.width,
                    p.height,
                    dpi,
                    src,
                    p.unsupported,
                    serde_json::to_string(&p.notes).unwrap_or_default(),
                    if p.unsupported.is_some() { "unsupported" } else { "pending" }
                ],
            )?;
        }
        tx.commit()?;
        Ok(id)
    }

    pub fn documents(&self, q: &str, status: &str) -> Result<Vec<DocRow>> {
        let c = self.c();
        let mut st = c.prepare(&format!(
            "SELECT {DOC_COLS} FROM documents d WHERE (?1 = '' OR instr(lower(d.name), lower(?1)) > 0 OR instr(lower(d.path), lower(?1)) > 0
               OR EXISTS (SELECT 1 FROM pages p WHERE p.doc_id = d.id AND instr(lower(COALESCE(p.text, '')), lower(?1)) > 0))
             AND (?2 = '' OR d.status = ?2) ORDER BY d.added_at DESC, d.id DESC LIMIT 5000"
        ))?;
        let rows = st
            .query_map(params![q, status], doc_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn document(&self, id: i64) -> Result<DocRow> {
        self.c()
            .query_row(
                &format!("SELECT {DOC_COLS} FROM documents d WHERE d.id = ?1"),
                [id],
                doc_row,
            )
            .optional()?
            .ok_or_else(|| Error::not_found("document", id))
    }

    pub fn pages(&self, id: i64) -> Result<Vec<PageRow>> {
        let c = self.c();
        let mut st = c.prepare(
            "SELECT idx, width, height, dpi, dpi_source, unsupported, notes, status, error, prep, mean_conf, words, low_words, duration_ms, edited_at, edits
             FROM pages WHERE doc_id = ?1 ORDER BY idx",
        )?;
        let rows = st
            .query_map([id], |r| {
                let notes: Option<String> = r.get(6)?;
                let err: Option<String> = r.get(8)?;
                let prep: Option<String> = r.get(9)?;
                let edits: Option<String> = r.get(15)?;
                Ok(PageRow {
                    idx: r.get(0)?,
                    width: r.get(1)?,
                    height: r.get(2)?,
                    dpi: r.get(3)?,
                    dpi_source: r.get(4)?,
                    unsupported: r.get(5)?,
                    notes: notes
                        .and_then(|n| serde_json::from_str(&n).ok())
                        .unwrap_or_default(),
                    status: r.get(7)?,
                    error: err.and_then(|e| serde_json::from_str(&e).ok()),
                    prep: prep.and_then(|p| serde_json::from_str(&p).ok()),
                    mean_conf: r.get(10)?,
                    words: r.get(11)?,
                    low_words: r.get(12)?,
                    duration_ms: r.get(13)?,
                    edited_at: r.get(14)?,
                    edits: edits
                        .and_then(|e| serde_json::from_str(&e).ok())
                        .unwrap_or_default(),
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn ocr(&self, id: i64, idx: i64) -> Result<Option<OcrPage>> {
        let v: Option<Option<String>> = self
            .c()
            .query_row(
                "SELECT ocr FROM pages WHERE doc_id = ?1 AND idx = ?2",
                params![id, idx],
                |r| r.get(0),
            )
            .optional()?;
        match v {
            None => Err(Error::not_found("page", idx + 1)),
            Some(None) => Ok(None),
            Some(Some(s)) => serde_json::from_str(&s)
                .map(Some)
                .map_err(|e| Error::new("db", format!("stored OCR result: {e}"))),
        }
    }

    pub fn set_options(&self, id: i64, opts: &DocOptions) -> Result<()> {
        self.c().execute(
            "UPDATE documents SET options = ?2 WHERE id = ?1",
            params![id, serde_json::to_string(opts).unwrap_or_default()],
        )?;
        Ok(())
    }

    pub fn enqueue(&self, id: i64) -> Result<bool> {
        let n = self.c().execute(
            "UPDATE documents SET status = 'queued', queued_at = ?2, error = NULL WHERE id = ?1 AND status NOT IN ('queued', 'running')",
            params![id, now_ms()],
        )?;
        Ok(n > 0)
    }

    pub fn queued(&self) -> Result<Vec<i64>> {
        let c = self.c();
        let mut st =
            c.prepare("SELECT id FROM documents WHERE status = 'queued' ORDER BY queued_at, id")?;
        let v = st
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<Vec<i64>>>()?;
        Ok(v)
    }

    pub fn claim_next(&self) -> Result<Option<i64>> {
        let c = self.c();
        let id: Option<i64> = c
            .query_row(
                "SELECT id FROM documents WHERE status = 'queued' ORDER BY queued_at, id LIMIT 1",
                [],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(id) = id {
            c.execute(
                "UPDATE documents SET status = 'running', started_at = ?2, finished_at = NULL, duration_ms = NULL, error = NULL WHERE id = ?1",
                params![id, now_ms()],
            )?;
            c.execute("UPDATE pages SET status = 'pending', error = NULL WHERE doc_id = ?1 AND status != 'unsupported'", [id])?;
        }
        Ok(id)
    }

    pub fn cancel_queued(&self, id: i64) -> Result<bool> {
        Ok(self.c().execute("UPDATE documents SET status = 'cancelled', queued_at = NULL WHERE id = ?1 AND status = 'queued'", [id])? > 0)
    }

    pub fn finish_doc(
        &self,
        id: i64,
        status: &str,
        error: Option<&Error>,
        engine: &str,
        duration_ms: i64,
    ) -> Result<()> {
        self.c().execute(
            "UPDATE documents SET status = ?2, error = ?3, engine = ?4, finished_at = ?5, duration_ms = ?6 WHERE id = ?1",
            params![id, status, error.map(|e| e.to_json()), engine, now_ms(), duration_ms],
        )?;
        Ok(())
    }

    pub fn page_running(&self, id: i64, idx: i64) -> Result<()> {
        self.c().execute(
            "UPDATE pages SET status = 'running' WHERE doc_id = ?1 AND idx = ?2",
            params![id, idx],
        )?;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn page_done(
        &self,
        id: i64,
        idx: i64,
        ocr: &OcrPage,
        prep: &PrepReport,
        low_conf: f32,
        duration_ms: i64,
        dpi: f64,
    ) -> Result<()> {
        self.c().execute(
            "UPDATE pages SET status = 'done', error = NULL, prep = ?3, ocr = ?4, edits = NULL, edit_ids = NULL, edited_at = NULL, mean_conf = ?5, words = ?6, low_words = ?7, duration_ms = ?8, dpi = ?9, text = ?10 WHERE doc_id = ?1 AND idx = ?2",
            params![
                id,
                idx,
                serde_json::to_string(prep).unwrap_or_default(),
                serde_json::to_string(ocr).unwrap_or_default(),
                ocr.mean_conf().map(|c| c as f64),
                ocr.word_count() as i64,
                ocr.low_conf_count(low_conf) as i64,
                duration_ms,
                dpi,
                ocr.text()
            ],
        )?;
        Ok(())
    }

    pub fn page_failed(&self, id: i64, idx: i64, status: &str, e: &Error) -> Result<()> {
        self.c().execute(
            "UPDATE pages SET status = ?3, error = ?4 WHERE doc_id = ?1 AND idx = ?2",
            params![id, idx, status, e.to_json()],
        )?;
        Ok(())
    }

    pub fn set_edits(
        &self,
        id: i64,
        idx: i64,
        edits: &BTreeMap<usize, String>,
        text: &str,
    ) -> Result<()> {
        let ids: Vec<usize> = edits.keys().copied().collect();
        let n = self.c().execute(
            "UPDATE pages SET edits = ?3, edit_ids = ?4, edited_at = ?5, text = ?6 WHERE doc_id = ?1 AND idx = ?2",
            params![
                id,
                idx,
                if edits.is_empty() { None } else { Some(serde_json::to_string(edits).unwrap_or_default()) },
                if ids.is_empty() { None } else { Some(serde_json::to_string(&ids).unwrap_or_default()) },
                if edits.is_empty() { None } else { Some(now_ms()) },
                text
            ],
        )?;
        if n == 0 {
            return Err(Error::not_found("page", idx + 1));
        }
        Ok(())
    }

    pub fn recount_low(&self, threshold: f32) -> Result<()> {
        let rows: Vec<(i64, i64, String)> = {
            let c = self.c();
            let mut st = c.prepare("SELECT doc_id, idx, ocr FROM pages WHERE ocr IS NOT NULL")?;
            let v = st
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            v
        };
        let c = self.c();
        for (d, i, o) in rows {
            if let Ok(p) = serde_json::from_str::<OcrPage>(&o) {
                c.execute(
                    "UPDATE pages SET low_words = ?3 WHERE doc_id = ?1 AND idx = ?2",
                    params![d, i, p.low_conf_count(threshold) as i64],
                )?;
            }
        }
        Ok(())
    }

    pub fn delete(&self, id: i64) -> Result<()> {
        let n = self.c().execute(
            "DELETE FROM documents WHERE id = ?1 AND status != 'running'",
            [id],
        )?;
        if n == 0 {
            self.document(id)?;
            return Err(Error::new("busy", "the document is being recognised").with("id", id));
        }
        Ok(())
    }
}
