use crate::model::{EntryState, Inventory, Origin, ReadStatus, State};
use crate::text::{Lang, Tx};
use std::io::Write;
use std::path::{Path, PathBuf};

pub fn civil(secs: i64) -> (i64, u32, u32, u32, u32, u32) {
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + i64::from(m <= 2);
    (
        y,
        m,
        d,
        (rem / 3600) as u32,
        (rem % 3600 / 60) as u32,
        (rem % 60) as u32,
    )
}

pub fn format_time(secs: i64, lang: Lang) -> String {
    let (y, m, d, h, mi, s) = civil(secs);
    match lang {
        Lang::De => format!("{d:02}.{m:02}.{y} {h:02}:{mi:02}:{s:02} UTC"),
        Lang::En => format!("{d:02}/{m:02}/{y} {h:02}:{mi:02}:{s:02} UTC"),
    }
}

pub fn stamp(secs: i64) -> String {
    let (y, m, d, h, mi, s) = civil(secs);
    format!("{y:04}{m:02}{d:02}-{h:02}{mi:02}{s:02}")
}

pub fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&#39;"),
            c => o.push(c),
        }
    }
    o
}

fn state_key(s: State) -> &'static str {
    match s {
        State::On => "state.on",
        State::Off => "state.off",
        State::Limited => "state.limited",
        State::NotSet => "state.not_set",
        State::Info => "state.info",
        State::Unavailable => "state.unavailable",
    }
}

pub(crate) fn entry_key(s: EntryState) -> &'static str {
    match s {
        EntryState::Allow => "entry.allow",
        EntryState::Deny => "entry.deny",
        EntryState::Enabled => "entry.enabled",
        EntryState::Disabled => "entry.disabled",
        EntryState::Unknown => "entry.unknown",
        EntryState::Listed => "entry.listed",
    }
}

fn read_key(s: ReadStatus) -> &'static str {
    match s {
        ReadStatus::Read => "read.read",
        ReadStatus::Missing => "read.missing",
        ReadStatus::Denied => "read.denied",
        ReadStatus::Error => "read.error",
    }
}

pub fn html(inv: &Inventory) -> String {
    let lang = Lang::parse(Some(&inv.lang));
    let tx = Tx(lang);
    let mut o = String::new();
    o.push_str(&format!(
        "<!doctype html>\n<html lang=\"{}\"><head><meta charset=\"utf-8\"><title>{}</title>\n<style>\
body{{font:13px/1.45 system-ui,sans-serif;margin:24px;color:#1d2228}}h1{{font-size:18px}}h2{{font-size:15px;margin:24px 0 6px;border-bottom:1px solid #ccd}}\
table{{border-collapse:collapse;width:100%;margin:4px 0 10px}}th,td{{border:1px solid #d5d8de;padding:3px 6px;text-align:left;vertical-align:top}}\
th{{background:#f1f3f6}}code{{font:12px ui-monospace,monospace;word-break:break-all}}.note{{background:#fff7e0;border:1px solid #e5c76b;padding:6px 8px}}\
.ro{{background:#e9f3ff;border:1px solid #9cc2ea;padding:6px 8px}}</style></head><body>\n",
        lang.code(),
        esc(&tx.t("html.title"))
    ));
    o.push_str(&format!("<h1>{}</h1>\n", esc(&tx.t("html.title"))));
    o.push_str(&format!("<p class=\"ro\">{}</p>\n", esc(&inv.read_only)));
    if let Some(n) = &inv.notice {
        o.push_str(&format!("<p class=\"note\">{}</p>\n", esc(n)));
    }
    let origin = match (&inv.origin, &inv.fixture) {
        (Origin::Fixture, Some(d)) => tx.f("fixture", &[("d", d)]),
        (Origin::Simulated, _) => tx.t("html.simulated"),
        _ => tx.t("html.live"),
    };
    o.push_str("<table>");
    for (k, v) in [
        (tx.t("html.generated"), format_time(inv.collected_at, lang)),
        (tx.t("html.os"), inv.host_os.clone()),
        (tx.t("html.origin"), origin),
        ("OpenPrivacy".into(), inv.version.clone()),
    ] {
        o.push_str(&format!(
            "<tr><th>{}</th><td>{}</td></tr>",
            esc(&k),
            esc(&v)
        ));
    }
    o.push_str("</table>\n");
    o.push_str(&format!(
        "<h2>{}</h2><table><tr><th>{}</th><th>{}</th><th>{}</th></tr>",
        esc(&tx.t("html.summary")),
        esc(&tx.t("html.setting")),
        esc(&tx.t("html.state")),
        esc(&tx.t("html.value"))
    ));
    for it in &inv.items {
        o.push_str(&format!(
            "<tr><td><a href=\"#{}\">{}</a></td><td>{}</td><td>{}</td></tr>",
            esc(&it.id),
            esc(&it.title),
            esc(&tx.t(state_key(it.state))),
            esc(&it.value)
        ));
    }
    o.push_str("</table>\n");
    for it in &inv.items {
        o.push_str(&format!(
            "<h2 id=\"{}\">{}</h2>\n",
            esc(&it.id),
            esc(&it.title)
        ));
        o.push_str(&format!(
            "<p><b>{}:</b> {} · {}</p>",
            esc(&tx.t("html.value")),
            esc(&tx.t(state_key(it.state))),
            esc(&it.value)
        ));
        if let Some(n) = &it.note {
            o.push_str(&format!(
                "<p><b>{}:</b> {}</p>",
                esc(&tx.t("html.note")),
                esc(n)
            ));
        }
        o.push_str(&format!(
            "<p><b>{}:</b> {}</p>",
            esc(&tx.t("html.meaning")),
            esc(&it.meaning)
        ));
        o.push_str(&format!(
            "<p><b>{}:</b> {}</p>",
            esc(&tx.t("html.change")),
            esc(&it.change)
        ));
        o.push_str(&format!(
            "<table><tr><th colspan=\"4\">{}</th></tr><tr><th>{}</th><th>{}</th><th>{}</th><th>{}</th></tr>",
            esc(&tx.t("html.sources")),
            esc(&tx.t("html.location")),
            esc(&tx.t("html.name")),
            esc(&tx.t("html.raw")),
            esc(&tx.t("html.state"))
        ));
        for s in &it.sources {
            o.push_str(&format!(
                "<tr><td><code>{}</code></td><td><code>{}</code></td><td><code>{}</code></td><td>{}</td></tr>",
                esc(&s.location),
                esc(&s.name),
                esc(s.raw.as_deref().unwrap_or("–")),
                esc(&s.detail.clone().unwrap_or_else(|| tx.t(read_key(s.status))))
            ));
        }
        o.push_str("</table>\n");
        if !it.entries.is_empty() {
            o.push_str(&format!(
                "<table><tr><th colspan=\"5\">{}</th></tr><tr><th>{}</th><th>{}</th><th>{}</th><th>{}</th><th>{}</th></tr>",
                esc(&tx.t("html.entries")),
                esc(&tx.t("html.name")),
                esc(&tx.t("html.state")),
                esc(&tx.t("html.value")),
                esc(&tx.t("html.last_used")),
                esc(&tx.t("html.detail"))
            ));
            for e in &it.entries {
                o.push_str(&format!(
                    "<tr><td>{}</td><td>{}</td><td><code>{}</code></td><td>{}</td><td>{}</td></tr>",
                    esc(&e.name),
                    esc(&tx.t(entry_key(e.state))),
                    esc(&e.value),
                    esc(&e
                        .last_used
                        .map(|t| format_time(t, lang))
                        .unwrap_or_else(|| "–".into())),
                    esc(e.detail.as_deref().unwrap_or(""))
                ));
            }
            o.push_str("</table>\n");
        }
    }
    o.push_str("</body></html>\n");
    o
}

pub fn render(inv: &Inventory, format: &str) -> Result<String, String> {
    match format {
        "json" => serde_json::to_string_pretty(inv).map_err(|e| e.to_string()),
        "html" => Ok(html(inv)),
        f => Err(format!("unknown export format: {f}")),
    }
}

pub fn default_path(data: &Path, format: &str, at: i64) -> PathBuf {
    data.join("exports")
        .join(format!("openprivacy-{}.{format}", stamp(at)))
}

pub fn write_new(path: &Path, content: &str, overwrite: bool) -> Result<u64, String> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .ok_or_else(|| format!("no folder in {}", path.display()))?;
    if !parent.is_dir() {
        return Err(format!("folder does not exist: {}", parent.display()));
    }
    if path.exists() && !overwrite {
        return Err(format!("file exists already: {}", path.display()));
    }
    if path.is_dir() {
        return Err(format!("is a folder: {}", path.display()));
    }
    let name = path
        .file_name()
        .ok_or_else(|| format!("no file name in {}", path.display()))?
        .to_string_lossy()
        .into_owned();
    let tmp = parent.join(format!(".{name}.{}.tmp", std::process::id()));
    let res = (|| -> std::io::Result<()> {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(content.as_bytes())?;
        f.sync_all()?;
        std::fs::rename(&tmp, path)
    })();
    if let Err(e) = res {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("cannot write {}: {e}", path.display()));
    }
    Ok(content.len() as u64)
}
