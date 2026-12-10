use crate::{strength, totp, Error, Result};
use serde::{Deserialize, Serialize};
use std::fmt;
use zeroize::{Zeroize, ZeroizeOnDrop};

pub const MAX_TITLE: usize = 200;
pub const MAX_USERNAME: usize = 500;
pub const MAX_PASSWORD: usize = 1000;
pub const MAX_URL: usize = 2000;
pub const MAX_URLS: usize = 20;
pub const MAX_NOTES: usize = 100_000;
pub const MAX_TAGS: usize = 30;
pub const MAX_TAG: usize = 50;
pub const MAX_FOLDER: usize = 100;
pub const MAX_HISTORY: usize = 5;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    #[default]
    Login,
    Note,
}

#[derive(Clone, Serialize, Deserialize, Zeroize, ZeroizeOnDrop, Default)]
pub struct OldPassword {
    pub password: String,
    #[zeroize(skip)]
    pub until: i64,
}

#[derive(Clone, Serialize, Deserialize, Zeroize, ZeroizeOnDrop, Default)]
pub struct Item {
    #[serde(default)]
    pub id: String,
    #[zeroize(skip)]
    #[serde(default)]
    pub kind: Kind,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub password: String,
    #[serde(default)]
    pub urls: Vec<String>,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub totp: String,
    #[serde(default)]
    pub folder: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[zeroize(skip)]
    #[serde(default)]
    pub favourite: bool,
    #[zeroize(skip)]
    #[serde(default)]
    pub created: i64,
    #[zeroize(skip)]
    #[serde(default)]
    pub updated: i64,
    #[zeroize(skip)]
    #[serde(default)]
    pub password_changed: i64,
    #[zeroize(skip)]
    #[serde(default)]
    pub rev: u64,
    #[zeroize(skip)]
    #[serde(default)]
    pub score: Option<u8>,
    #[serde(default)]
    pub history: Vec<OldPassword>,
}

impl fmt::Debug for Item {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Item")
            .field("id", &self.id)
            .field("kind", &self.kind)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Meta {
    pub id: String,
    pub kind: Kind,
    pub title: String,
    pub username: String,
    pub url: String,
    pub folder: String,
    pub tags: Vec<String>,
    pub favourite: bool,
    pub created: i64,
    pub updated: i64,
    pub password_changed: i64,
    pub has_password: bool,
    pub has_totp: bool,
    pub has_notes: bool,
    pub score: Option<u8>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Detail {
    #[serde(flatten)]
    pub meta: Meta,
    pub urls: Vec<String>,
    pub history: usize,
    pub totp_info: Option<totp::Info>,
    pub password_len: usize,
}

impl Item {
    pub fn new(id: String, now: i64) -> Item {
        let mut it = Item::default();
        it.id = id;
        it.created = now;
        it
    }

    pub fn meta(&self) -> Meta {
        Meta {
            id: self.id.clone(),
            kind: self.kind,
            title: self.title.clone(),
            username: self.username.clone(),
            url: self.urls.first().cloned().unwrap_or_default(),
            folder: self.folder.clone(),
            tags: self.tags.clone(),
            favourite: self.favourite,
            created: self.created,
            updated: self.updated,
            password_changed: self.password_changed,
            has_password: !self.password.is_empty(),
            has_totp: !self.totp.is_empty(),
            has_notes: !self.notes.is_empty(),
            score: self.score,
        }
    }

    pub fn detail(&self) -> Detail {
        Detail {
            meta: self.meta(),
            urls: self.urls.clone(),
            history: self.history.len(),
            totp_info: totp::Totp::parse(&self.totp).ok().map(|t| t.info()),
            password_len: self.password.chars().count(),
        }
    }

    pub fn search_text(&self) -> String {
        let mut s = format!(
            "{} {} {} {}",
            self.title,
            self.username,
            self.folder,
            self.tags.join(" ")
        );
        for u in &self.urls {
            s.push(' ');
            s.push_str(u);
        }
        s.to_lowercase()
    }

    pub fn set_password(&mut self, pw: String, now: i64) {
        if pw == self.password {
            return;
        }
        if !self.password.is_empty() {
            let old = std::mem::take(&mut self.password);
            self.history.insert(
                0,
                OldPassword {
                    password: old,
                    until: now,
                },
            );
            self.history.truncate(MAX_HISTORY);
        }
        self.password = pw;
        self.password_changed = now;
        self.score = if self.password.is_empty() {
            None
        } else {
            Some(strength::score(
                &self.password,
                &[&self.username, &self.title],
            ))
        };
    }
}

#[derive(Default, Deserialize, Zeroize, ZeroizeOnDrop)]
#[serde(deny_unknown_fields)]
pub struct Input {
    #[zeroize(skip)]
    pub kind: Option<Kind>,
    pub title: Option<String>,
    pub username: Option<String>,
    pub password: Option<String>,
    pub urls: Option<Vec<String>>,
    pub notes: Option<String>,
    pub totp: Option<String>,
    pub folder: Option<String>,
    pub tags: Option<Vec<String>>,
    #[zeroize(skip)]
    pub favourite: Option<bool>,
}

fn no_control(field: &str, s: &str) -> Result<()> {
    if s.chars().any(|c| c.is_control()) {
        return Err(Error::new(
            "control_chars",
            format!("{field} contains control characters"),
        )
        .with("field", field));
    }
    Ok(())
}

fn limit(field: &str, s: &str, max: usize) -> Result<()> {
    if s.chars().count() > max {
        return Err(
            Error::new("too_long", format!("{field}: at most {max} characters"))
                .with("field", field)
                .with("max", max),
        );
    }
    Ok(())
}

pub fn clean_tags(tags: &[String]) -> Result<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    for t in tags {
        let t = t.trim();
        if t.is_empty() {
            continue;
        }
        limit("tags", t, MAX_TAG)?;
        no_control("tags", t)?;
        if !out.iter().any(|x| x.eq_ignore_ascii_case(t)) {
            out.push(t.to_string());
        }
    }
    if out.len() > MAX_TAGS {
        return Err(
            Error::new("too_many_tags", format!("at most {MAX_TAGS} tags")).with("max", MAX_TAGS),
        );
    }
    Ok(out)
}

pub fn clean_folder(f: &str) -> Result<String> {
    let f = f.trim();
    limit("folder", f, MAX_FOLDER)?;
    no_control("folder", f)?;
    Ok(f.to_string())
}

impl Input {
    pub fn apply(&mut self, it: &mut Item, now: i64) -> Result<()> {
        if let Some(k) = self.kind {
            it.kind = k;
        }
        if let Some(t) = self.title.take() {
            let t = t.trim().to_string();
            limit("title", &t, MAX_TITLE)?;
            no_control("title", &t)?;
            it.title = t;
        }
        if it.title.is_empty() {
            return Err(Error::required("title"));
        }
        if let Some(u) = self.username.take() {
            limit("username", &u, MAX_USERNAME)?;
            no_control("username", &u)?;
            it.username = u.trim().to_string();
        }
        if let Some(urls) = self.urls.take() {
            let urls: Vec<String> = urls
                .iter()
                .map(|u| u.trim().to_string())
                .filter(|u| !u.is_empty())
                .collect();
            if urls.len() > MAX_URLS {
                return Err(
                    Error::new("too_many_urls", format!("at most {MAX_URLS} addresses"))
                        .with("max", MAX_URLS),
                );
            }
            for u in &urls {
                limit("urls", u, MAX_URL)?;
                no_control("urls", u)?;
            }
            it.urls = urls;
        }
        if let Some(n) = self.notes.take() {
            limit("notes", &n, MAX_NOTES)?;
            it.notes = n;
        }
        if let Some(t) = self.totp.take() {
            let t = t.trim();
            it.totp = if t.is_empty() {
                String::new()
            } else {
                totp::Totp::parse(t)
                    .map_err(|e| e.with("field", "totp"))?
                    .to_uri()
            };
        }
        if let Some(f) = self.folder.take() {
            it.folder = clean_folder(&f)?;
        }
        if let Some(t) = self.tags.take() {
            it.tags = clean_tags(&t)?;
        }
        if let Some(f) = self.favourite {
            it.favourite = f;
        }
        if let Some(p) = self.password.take() {
            limit("password", &p, MAX_PASSWORD)?;
            no_control("password", &p)?;
            it.set_password(p, now);
        } else if it.score.is_none() && !it.password.is_empty() {
            it.score = Some(strength::score(&it.password, &[&it.username, &it.title]));
        }
        it.updated = now;
        it.rev += 1;
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Field {
    Password,
    Username,
    Notes,
    Totp,
    TotpCode,
    History,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_output_has_no_secrets() {
        let mut it = Item::new("a".into(), 0);
        it.title = "Mail".into();
        it.password = "hunter2-SECRET".into();
        it.notes = "pin 1234".into();
        let d = format!("{it:?}");
        assert!(!d.contains("SECRET") && !d.contains("1234") && !d.contains("Mail"));
    }

    #[test]
    fn meta_has_no_secrets() {
        let mut it = Item::new("a".into(), 0);
        it.title = "Mail".into();
        let mut inp = Input::default();
        inp.password = Some("pw-SECRET-1".into());
        inp.notes = Some("note-SECRET".into());
        inp.totp = Some("JBSWY3DPEHPK3PXP".into());
        inp.apply(&mut it, 5).unwrap();
        let j = serde_json::to_string(&it.detail()).unwrap();
        assert!(
            !j.contains("SECRET") && !j.contains("JBSWY3DPEHPK3PXP"),
            "{j}"
        );
        assert!(j.contains("\"has_password\":true"));
    }

    #[test]
    fn password_history_and_zeroize() {
        let mut it = Item::default();
        it.title = "x".into();
        it.set_password("one".into(), 1);
        it.set_password("two".into(), 2);
        it.set_password("two".into(), 3);
        assert_eq!(it.history.len(), 1);
        assert_eq!(it.history[0].password, "one");
        assert_eq!(it.password_changed, 2);
        it.zeroize();
        assert!(it.password.is_empty() && it.title.is_empty() && it.history.is_empty());
    }

    #[test]
    fn validation() {
        let mut it = Item::default();
        let e = Input::default().apply(&mut it, 1).unwrap_err();
        assert_eq!(e.code, "required");
        let mut inp = Input::default();
        inp.title = Some("a\u{7}".into());
        let e = inp.apply(&mut it, 1).unwrap_err();
        assert_eq!(e.code, "control_chars");
        let mut inp = Input::default();
        inp.title = Some("a".into());
        inp.totp = Some("otpauth://totp/x?secret=!!".into());
        let e = inp.apply(&mut it, 1).unwrap_err();
        assert_eq!(e.params["field"], "totp");
        let mut ok = Input::default();
        ok.title = Some(" Bank ".into());
        ok.tags = Some(vec!["a".into(), "A".into(), " ".into(), "b".into()]);
        ok.apply(&mut it, 1).unwrap();
        assert_eq!(it.title, "Bank");
        assert_eq!(it.tags, vec!["a", "b"]);
        assert_eq!(it.rev, 1);
    }
}
