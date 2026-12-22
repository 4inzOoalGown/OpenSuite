use crate::item::{Item, Kind};
use serde::Serialize;
use std::collections::HashMap;

pub const OLD_DAYS: i64 = 365;

#[derive(Debug, Clone, Serialize)]
pub struct Entry {
    pub id: String,
    pub title: String,
    pub username: String,
    pub score: Option<u8>,
    pub password_changed: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub logins: usize,
    pub with_password: usize,
    pub weak: Vec<Entry>,
    pub reused: Vec<Vec<Entry>>,
    pub old: Vec<Entry>,
    pub insecure_url: Vec<Entry>,
    pub with_totp: usize,
    pub checked_at: i64,
}

fn entry(it: &Item) -> Entry {
    Entry {
        id: it.id.clone(),
        title: it.title.clone(),
        username: it.username.clone(),
        score: it.score,
        password_changed: it.password_changed,
    }
}

pub fn build(items: &[Item], now: i64) -> Report {
    let logins: Vec<&Item> = items.iter().filter(|i| i.kind == Kind::Login).collect();
    let with_pw: Vec<&Item> = logins
        .iter()
        .copied()
        .filter(|i| !i.password.is_empty())
        .collect();
    let mut groups: HashMap<&str, Vec<&Item>> = HashMap::new();
    for it in &with_pw {
        groups.entry(it.password.as_str()).or_default().push(it);
    }
    let mut reused: Vec<Vec<Entry>> = groups
        .into_values()
        .filter(|g| g.len() > 1)
        .map(|g| g.into_iter().map(entry).collect())
        .collect();
    for g in &mut reused {
        g.sort_by_key(|a| a.title.to_lowercase());
    }
    reused.sort_by(|a, b| {
        b.len()
            .cmp(&a.len())
            .then_with(|| a[0].title.to_lowercase().cmp(&b[0].title.to_lowercase()))
    });
    let mut weak: Vec<Entry> = with_pw
        .iter()
        .filter(|i| i.score.unwrap_or(0) <= 2)
        .map(|i| entry(i))
        .collect();
    weak.sort_by_key(|e| (e.score, e.title.to_lowercase()));
    let cutoff = now - OLD_DAYS * 86_400_000;
    let mut old: Vec<Entry> = with_pw
        .iter()
        .filter(|i| i.password_changed > 0 && i.password_changed < cutoff)
        .map(|i| entry(i))
        .collect();
    old.sort_by_key(|e| e.password_changed);
    let insecure_url = logins
        .iter()
        .filter(|i| {
            i.urls
                .iter()
                .any(|u| u.to_ascii_lowercase().starts_with("http://"))
        })
        .map(|i| entry(i))
        .collect();
    Report {
        logins: logins.len(),
        with_password: with_pw.len(),
        weak,
        reused,
        old,
        insecure_url,
        with_totp: logins.iter().filter(|i| !i.totp.is_empty()).count(),
        checked_at: now,
    }
}
