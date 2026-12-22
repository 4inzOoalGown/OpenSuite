use crate::item::{Input, Item, Kind};
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use zeroize::Zeroizing;

pub const MAX_IMPORT: usize = 50 * 1024 * 1024;
pub const MAX_ROWS: usize = 100_000;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Format {
    #[default]
    Auto,
    Generic,
    Bitwarden,
    Keepassxc,
    Keepass2,
    Chromium,
    Firefox,
    Apple,
}

impl Format {
    fn is_browser(self) -> bool {
        matches!(self, Format::Chromium | Format::Firefox | Format::Apple)
    }
}

const INTERNAL_URLS: [&str; 4] = ["chrome://", "about:", "resource://", "moz-extension://"];

#[derive(Debug, Clone, Serialize)]
pub struct Problem {
    pub row: usize,
    pub code: &'static str,
    pub field: Option<String>,
}

pub struct Parsed {
    pub format: Format,
    pub columns: Vec<String>,
    pub items: Vec<Item>,
    pub problems: Vec<Problem>,
}

#[derive(Default)]
struct Map {
    title: Option<usize>,
    username: Option<usize>,
    password: Option<usize>,
    url: Option<usize>,
    notes: Option<usize>,
    totp: Option<usize>,
    folder: Option<usize>,
    tags: Option<usize>,
    favourite: Option<usize>,
    kind: Option<usize>,
    fields: Option<usize>,
    password_changed: Option<usize>,
}

fn find(cols: &[String], names: &[&str]) -> Option<usize> {
    names.iter().find_map(|n| cols.iter().position(|c| c == n))
}

fn detect(cols: &[String]) -> Format {
    let has = |n: &str| cols.iter().any(|c| c == n);
    let all = |names: &[&str]| names.iter().all(|n| has(n));
    let only = |names: &[&str]| cols.iter().all(|c| names.contains(&c.as_str()));
    if has("login_password") && has("name") {
        Format::Bitwarden
    } else if has("group") && has("title") && has("password") {
        Format::Keepassxc
    } else if has("account") && has("login name") {
        Format::Keepass2
    } else if all(&[
        "url",
        "username",
        "password",
        "httprealm",
        "formactionorigin",
    ]) {
        Format::Firefox
    } else if all(&["title", "url", "username", "password", "otpauth"])
        && only(&["title", "url", "username", "password", "notes", "otpauth"])
    {
        Format::Apple
    } else if cols
        .iter()
        .take(4)
        .eq(["name", "url", "username", "password"].iter())
        && (cols.len() == 4 || cols[4..] == ["note"])
    {
        Format::Chromium
    } else {
        Format::Generic
    }
}

fn map_for(f: Format, cols: &[String]) -> Map {
    match f {
        Format::Bitwarden => Map {
            title: find(cols, &["name"]),
            username: find(cols, &["login_username"]),
            password: find(cols, &["login_password"]),
            url: find(cols, &["login_uri"]),
            notes: find(cols, &["notes"]),
            totp: find(cols, &["login_totp"]),
            folder: find(cols, &["folder"]),
            favourite: find(cols, &["favorite"]),
            kind: find(cols, &["type"]),
            fields: find(cols, &["fields"]),
            tags: None,
            password_changed: None,
        },
        Format::Keepassxc => Map {
            title: find(cols, &["title"]),
            username: find(cols, &["username"]),
            password: find(cols, &["password"]),
            url: find(cols, &["url"]),
            notes: find(cols, &["notes"]),
            totp: find(cols, &["totp"]),
            folder: find(cols, &["group"]),
            ..Default::default()
        },
        Format::Keepass2 => Map {
            title: find(cols, &["account"]),
            username: find(cols, &["login name"]),
            password: find(cols, &["password"]),
            url: find(cols, &["web site"]),
            notes: find(cols, &["comments"]),
            ..Default::default()
        },
        Format::Chromium => Map {
            title: find(cols, &["name"]),
            username: find(cols, &["username"]),
            password: find(cols, &["password"]),
            url: find(cols, &["url"]),
            notes: find(cols, &["note"]),
            ..Default::default()
        },
        Format::Firefox => Map {
            username: find(cols, &["username"]),
            password: find(cols, &["password"]),
            url: find(cols, &["url"]),
            password_changed: find(cols, &["timepasswordchanged"]),
            ..Default::default()
        },
        Format::Apple => Map {
            title: find(cols, &["title"]),
            username: find(cols, &["username"]),
            password: find(cols, &["password"]),
            url: find(cols, &["url"]),
            notes: find(cols, &["notes"]),
            totp: find(cols, &["otpauth"]),
            ..Default::default()
        },
        Format::Generic | Format::Auto => Map {
            title: find(cols, &["title", "name", "account"]),
            username: find(cols, &["username", "user", "login", "login name", "email"]),
            password: find(cols, &["password", "pass"]),
            url: find(
                cols,
                &["url", "urls", "uri", "website", "web site", "login_uri"],
            ),
            notes: find(cols, &["notes", "note", "comments", "extra"]),
            totp: find(cols, &["totp", "otp", "otpauth", "login_totp"]),
            folder: find(cols, &["folder", "group", "grouping"]),
            tags: find(cols, &["tags", "labels"]),
            favourite: find(cols, &["favourite", "favorite", "fav"]),
            kind: find(cols, &["kind", "type"]),
            fields: None,
            password_changed: None,
        },
    }
}

fn folder_from(f: Format, raw: &str) -> String {
    let raw = raw.trim();
    if f == Format::Keepassxc {
        let parts: Vec<&str> = raw.split('/').filter(|p| !p.is_empty()).collect();
        let parts = if parts.first() == Some(&"Root") {
            &parts[1..]
        } else {
            &parts[..]
        };
        return parts.join("/");
    }
    raw.to_string()
}

fn host_of(url: &str) -> String {
    let u = url.split("://").nth(1).unwrap_or(url);
    u.split(['/', '?', '#']).next().unwrap_or("").to_string()
}

fn site_of(format: Format, url: &str) -> String {
    let host = host_of(url);
    if format.is_browser() {
        return host.rsplit('@').next().unwrap_or("").to_string();
    }
    host
}

fn is_internal(url: &str) -> bool {
    INTERNAL_URLS.iter().any(|p| {
        url.get(..p.len())
            .is_some_and(|s| s.eq_ignore_ascii_case(p))
    })
}

pub fn parse(bytes: &[u8], format: Format, now: i64) -> Result<Parsed> {
    if bytes.len() > MAX_IMPORT {
        return Err(Error::new("too_large", "the file is too large")
            .with("max", MAX_IMPORT / (1024 * 1024)));
    }
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    if std::str::from_utf8(bytes).is_err() {
        return Err(Error::new("csv_not_utf8", "the file is not UTF-8 text"));
    }
    let mut rd = csv::ReaderBuilder::new()
        .flexible(true)
        .has_headers(true)
        .from_reader(bytes);
    let cols: Vec<String> = rd
        .headers()
        .map_err(|_| Error::new("csv_unreadable", "the file is not readable as CSV"))?
        .iter()
        .map(|h| h.trim().to_lowercase())
        .collect();
    let format = if format == Format::Auto {
        detect(&cols)
    } else {
        format
    };
    let m = map_for(format, &cols);
    if m.title.is_none() && m.username.is_none() && m.password.is_none() {
        return Err(Error::new(
            "csv_no_columns",
            "no title, username or password column was found",
        )
        .with("columns", cols.join(", ")));
    }
    let mut items = Vec::new();
    let mut problems = Vec::new();
    let mut rec = csv::StringRecord::new();
    let mut row = 1usize;
    loop {
        match rd.read_record(&mut rec) {
            Ok(false) => break,
            Ok(true) => {}
            Err(_) => {
                problems.push(Problem {
                    row: row + 1,
                    code: "csv_row_unreadable",
                    field: None,
                });
                row += 1;
                continue;
            }
        }
        row += 1;
        if items.len() >= MAX_ROWS {
            return Err(Error::new("too_many_rows", "too many rows").with("max", MAX_ROWS));
        }
        let get = |i: Option<usize>| -> Zeroizing<String> {
            Zeroizing::new(i.and_then(|i| rec.get(i)).unwrap_or("").to_string())
        };
        if rec.iter().all(|v| v.trim().is_empty()) {
            continue;
        }
        let kind_raw = get(m.kind).trim().to_lowercase();
        let kind = match kind_raw.as_str() {
            "" | "login" | "1" => Kind::Login,
            "note" | "securenote" | "secure_note" | "2" => Kind::Note,
            _ => {
                problems.push(Problem {
                    row,
                    code: "unsupported_type",
                    field: Some(kind_raw.clone()),
                });
                continue;
            }
        };
        let url_raw = get(m.url);
        let urls: Vec<String> = if format == Format::Bitwarden {
            url_raw
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        } else {
            url_raw
                .lines()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        };
        if format.is_browser() && urls.first().is_some_and(|u| is_internal(u)) {
            problems.push(Problem {
                row,
                code: "browser_internal",
                field: None,
            });
            continue;
        }
        let username = get(m.username);
        let mut title = get(m.title).trim().to_string();
        if title.is_empty() {
            title = urls
                .first()
                .map(|u| site_of(format, u))
                .filter(|h| !h.is_empty())
                .unwrap_or_else(|| username.trim().to_string());
        }
        if title.is_empty() {
            problems.push(Problem {
                row,
                code: "no_title",
                field: None,
            });
            continue;
        }
        let mut notes = get(m.notes);
        let extra = get(m.fields);
        if !extra.trim().is_empty() {
            if !notes.is_empty() {
                notes.push_str("\n\n");
            }
            notes.push_str(extra.trim());
        }
        let fav = get(m.favourite).trim().to_lowercase();
        let tags: Vec<String> = get(m.tags)
            .split([',', ';'])
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        let totp = get(m.totp).trim().to_string();
        let mut it = Item::new(crate::random_id(), now);
        let mut input = Input::default();
        input.kind = Some(kind);
        input.title = Some(title.chars().take(crate::item::MAX_TITLE).collect());
        input.username = Some(username.to_string());
        input.password = Some(get(m.password).to_string());
        input.urls = Some(urls);
        input.notes = Some(notes.to_string());
        input.folder = Some(folder_from(format, &get(m.folder)));
        input.tags = Some(tags);
        input.favourite = Some(matches!(fav.as_str(), "1" | "true" | "yes" | "x"));
        if let Err(e) = input.apply(&mut it, now) {
            problems.push(Problem {
                row,
                code: e.code,
                field: e
                    .params
                    .get("field")
                    .and_then(|v| v.as_str())
                    .map(String::from),
            });
            continue;
        }
        let changed = get(m.password_changed).trim().parse::<i64>().unwrap_or(0);
        if changed > 0 && changed < now && !it.password.is_empty() {
            it.password_changed = changed;
        }
        if !totp.is_empty() {
            let mut t = Input::default();
            t.totp = Some(totp);
            if t.apply(&mut it, now).is_err() {
                problems.push(Problem {
                    row,
                    code: "totp_skipped",
                    field: Some("totp".into()),
                });
            }
        }
        it.rev = 1;
        items.push(it);
    }
    Ok(Parsed {
        format,
        columns: cols,
        items,
        problems,
    })
}

pub fn export(items: &[Item]) -> Zeroizing<Vec<u8>> {
    let mut w = csv::WriterBuilder::new().from_writer(Vec::new());
    let _ = w.write_record([
        "kind",
        "title",
        "username",
        "password",
        "url",
        "notes",
        "totp",
        "folder",
        "tags",
        "favourite",
    ]);
    for it in items {
        let kind = match it.kind {
            Kind::Login => "login",
            Kind::Note => "note",
        };
        let urls = Zeroizing::new(it.urls.join("\n"));
        let tags = it.tags.join(", ");
        let _ = w.write_record([
            kind,
            &it.title,
            &it.username,
            &it.password,
            &urls,
            &it.notes,
            &it.totp,
            &it.folder,
            &tags,
            if it.favourite { "1" } else { "" },
        ]);
    }
    Zeroizing::new(w.into_inner().unwrap_or_default())
}

pub fn duplicate_key(it: &Item) -> String {
    format!(
        "{}\u{1}{}\u{1}{}",
        it.title.to_lowercase(),
        it.username.to_lowercase(),
        it.urls
            .first()
            .map(|u| host_of(u).to_lowercase())
            .unwrap_or_default()
    )
}

pub fn count_by<'a>(items: impl Iterator<Item = &'a Item>) -> HashMap<String, usize> {
    let mut m = HashMap::new();
    for it in items {
        *m.entry(duplicate_key(it)).or_insert(0) += 1;
    }
    m
}
