use crate::config::{Category, Config, ListKind};
use crate::domain::{self, DomainSet, Pattern};
use crate::{Error, Result};
use serde::Serialize;
use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct ParseReport {
    pub lines: usize,
    pub entries: usize,
    pub exceptions: usize,
    pub unsupported: usize,
    pub invalid: usize,
}

#[derive(Debug, Default, Clone)]
pub struct Parsed {
    pub set: DomainSet,
    pub exceptions: DomainSet,
    pub report: ParseReport,
}

const HOSTS_SKIP: [&str; 8] = [
    "localhost",
    "localhost.localdomain",
    "local",
    "broadcasthost",
    "ip6-localhost",
    "ip6-loopback",
    "ip6-localnet",
    "0.0.0.0",
];

pub fn parse(text: &str) -> Parsed {
    let mut p = Parsed::default();
    for raw in text.lines() {
        p.report.lines += 1;
        let line = raw.trim().trim_start_matches('\u{feff}');
        if line.is_empty()
            || line.starts_with('#')
            || line.starts_with('!')
            || line.starts_with('[')
        {
            continue;
        }
        if let Some(rest) = line.strip_prefix("@@") {
            match adblock(rest) {
                Some(Some(n)) => {
                    p.exceptions.insert(&n, Pattern::WithSubdomains);
                    p.report.exceptions += 1;
                }
                Some(None) => p.report.unsupported += 1,
                None => p.report.invalid += 1,
            }
            continue;
        }
        if line.starts_with("||") {
            match adblock(line) {
                Some(Some(n)) => {
                    p.set.insert(&n, Pattern::WithSubdomains);
                    p.report.entries += 1;
                }
                Some(None) => p.report.unsupported += 1,
                None => p.report.invalid += 1,
            }
            continue;
        }
        if line.contains("##")
            || line.contains("#@#")
            || line.starts_with('/')
            || line.starts_with('|')
        {
            p.report.unsupported += 1;
            continue;
        }
        let line = line.split('#').next().unwrap_or("").trim();
        let mut parts = line.split_whitespace();
        let first = parts.next().unwrap_or("");
        if first.parse::<std::net::IpAddr>().is_ok() {
            let mut any = false;
            for h in parts {
                any = true;
                if HOSTS_SKIP.contains(&h.to_ascii_lowercase().as_str()) {
                    continue;
                }
                match domain::normalize(h).filter(|n| domain::is_listable(n)) {
                    Some(n) => {
                        p.set.insert(&n, Pattern::Exact);
                        p.report.entries += 1;
                    }
                    None => p.report.invalid += 1,
                }
            }
            if !any {
                p.report.invalid += 1;
            }
            continue;
        }
        if parts.next().is_some() {
            p.report.invalid += 1;
            continue;
        }
        if let Some(rest) = first.strip_prefix("*.") {
            match domain::normalize(rest).filter(|n| domain::is_listable(n)) {
                Some(n) => {
                    p.set.insert(&n, Pattern::SubdomainsOnly);
                    p.report.entries += 1;
                }
                None => p.report.invalid += 1,
            }
            continue;
        }
        match domain::normalize(first).filter(|n| domain::is_listable(n)) {
            Some(n) => {
                p.set.insert(&n, Pattern::Exact);
                p.report.entries += 1;
            }
            None => p.report.invalid += 1,
        }
    }
    p
}

fn adblock(line: &str) -> Option<Option<String>> {
    let rest = line.strip_prefix("||")?;
    let (body, opts) = match rest.split_once('$') {
        Some((b, o)) => (b, Some(o)),
        None => (rest, None),
    };
    if let Some(o) = opts {
        if !o
            .split(',')
            .all(|x| matches!(x.trim(), "important" | "all" | "document"))
        {
            return Some(None);
        }
    }
    let host = match body.strip_suffix('^') {
        Some(h) => h,
        None if body.contains(['/', '*', '^']) => return Some(None),
        None => body,
    };
    if host.contains(['/', '*', '^', ':']) {
        return Some(None);
    }
    domain::normalize(host)
        .filter(|n| domain::is_listable(n))
        .map(Some)
}

pub fn check_format(text: &str, p: &Parsed) -> Result<()> {
    let head: String = text
        .chars()
        .take(1024)
        .collect::<String>()
        .to_ascii_lowercase();
    if head.trim_start().starts_with('<') && (head.contains("<html") || head.contains("<!doctype"))
    {
        return Err(Error::new(
            "list_format",
            "this is an HTML page, not a filter list",
        ));
    }
    if p.report.entries + p.report.exceptions == 0 {
        return Err(Error::new("list_empty", "no usable domain entries found"));
    }
    if p.report.invalid > p.report.entries + p.report.exceptions {
        return Err(Error::new(
            "list_format",
            format!(
                "{} lines could not be read, only {} entries could",
                p.report.invalid, p.report.entries
            ),
        )
        .with("invalid", p.report.invalid as u64)
        .with("entries", p.report.entries as u64));
    }
    Ok(())
}

pub fn list_file(data: &Path, id: &str) -> PathBuf {
    data.join("lists").join(format!("{id}.txt"))
}

pub fn generation_file(data: &Path) -> PathBuf {
    data.join("lists").join("generation")
}

pub fn bump_generation(data: &Path) {
    let _ = crate::write_atomic(
        &generation_file(data),
        crate::now_ms().to_string().as_bytes(),
    );
}

#[derive(Debug)]
pub struct CompiledList {
    pub id: String,
    pub name: String,
    pub kind: ListKind,
    pub category: Category,
    pub parsed: Parsed,
}

impl CompiledList {
    fn check<'a>(&'a self, stage: Stage, found: Found, rule: &Option<String>) -> Check<'a> {
        Check {
            stage,
            list: &self.id,
            list_name: &self.name,
            category: Some(self.category),
            found,
            rule: rule.clone(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    OwnAllow,
    AllowList,
    OwnBlock,
    BlockList,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Found {
    Match,
    Nothing,
    Exception,
    CategoryOff,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Check<'a> {
    pub stage: Stage,
    pub list: &'a str,
    pub list_name: &'a str,
    pub category: Option<Category>,
    pub found: Found,
    pub rule: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Below {
    pub count: usize,
    pub examples: Vec<String>,
}

#[derive(Debug, Default)]
pub struct Filters {
    pub lists: Vec<CompiledList>,
    pub user_block: DomainSet,
    pub user_allow: DomainSet,
    pub load_errors: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "decision", rename_all = "snake_case")]
pub enum Decision {
    None,
    Allowed {
        by: String,
        rule: String,
    },
    Blocked {
        by: String,
        rule: String,
        category: Option<Category>,
    },
}

impl Filters {
    pub fn load(data: &Path, c: &Config) -> Arc<Filters> {
        Arc::new(Filters::read(data, c))
    }

    pub fn read(data: &Path, c: &Config) -> Filters {
        let mut f = Filters::default();
        for r in &c.rules.block {
            f.user_block.insert_rule(r);
        }
        for r in &c.rules.allow {
            f.user_allow.insert_rule(r);
        }
        for l in c.lists.iter().filter(|l| l.enabled) {
            let path = list_file(data, &l.id);
            match std::fs::read_to_string(&path) {
                Ok(text) => f.lists.push(CompiledList {
                    id: l.id.clone(),
                    name: l.name.clone(),
                    kind: l.kind,
                    category: l.category,
                    parsed: parse(&text),
                }),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    f.load_errors.push((l.id.clone(), "not_downloaded".into()))
                }
                Err(e) => f.load_errors.push((l.id.clone(), e.to_string())),
            }
        }
        f
    }

    pub fn entries(&self) -> usize {
        self.lists.iter().map(|l| l.parsed.set.len()).sum::<usize>()
            + self.user_block.len()
            + self.user_allow.len()
    }

    pub fn decide(&self, name: &str, cats: &[Category]) -> Decision {
        self.walk(name, cats, &mut |_| {})
    }

    pub fn walk(&self, name: &str, cats: &[Category], on: &mut dyn FnMut(Check)) -> Decision {
        let own = |stage, rule: &Option<String>| Check {
            stage,
            list: "custom",
            list_name: "",
            category: None,
            found: if rule.is_some() {
                Found::Match
            } else {
                Found::Nothing
            },
            rule: rule.clone(),
        };
        let r = self.user_allow.matches(name);
        on(own(Stage::OwnAllow, &r));
        if let Some(rule) = r {
            return Decision::Allowed {
                by: "custom".into(),
                rule,
            };
        }
        for l in self.lists.iter().filter(|l| l.kind == ListKind::Allow) {
            let r = l.parsed.set.matches(name);
            on(l.check(
                Stage::AllowList,
                if r.is_some() {
                    Found::Match
                } else {
                    Found::Nothing
                },
                &r,
            ));
            if let Some(rule) = r {
                return Decision::Allowed {
                    by: l.id.clone(),
                    rule,
                };
            }
        }
        let r = self.user_block.matches(name);
        on(own(Stage::OwnBlock, &r));
        if let Some(rule) = r {
            return Decision::Blocked {
                by: "custom".into(),
                rule,
                category: None,
            };
        }
        for l in self.lists.iter().filter(|l| l.kind == ListKind::Block) {
            if !cats.contains(&l.category) {
                on(l.check(Stage::BlockList, Found::CategoryOff, &None));
                continue;
            }
            let r = l.parsed.set.matches(name);
            if r.is_none() {
                on(l.check(Stage::BlockList, Found::Nothing, &r));
                continue;
            }
            let exception = l.parsed.exceptions.matches(name);
            if exception.is_some() {
                on(l.check(Stage::BlockList, Found::Exception, &exception));
                continue;
            }
            on(l.check(Stage::BlockList, Found::Match, &r));
            if let Some(rule) = r {
                return Decision::Blocked {
                    by: l.id.clone(),
                    rule,
                    category: Some(l.category),
                };
            }
        }
        Decision::None
    }

    pub fn rules_below(&self, name: &str, kind: ListKind) -> Below {
        let own = match kind {
            ListKind::Allow => &self.user_allow,
            ListKind::Block => &self.user_block,
        };
        let mut seen = HashSet::new();
        let lists = self.lists.iter().filter(|l| l.kind == kind);
        for set in std::iter::once(own).chain(lists.map(|l| &l.parsed.set)) {
            seen.extend(set.below(name));
        }
        let mut examples = BTreeSet::new();
        for n in &seen {
            examples.insert(*n);
            if examples.len() > 8 {
                examples.pop_last();
            }
        }
        Below {
            count: seen.len(),
            examples: examples.into_iter().map(str::to_string).collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosts_format() {
        let p = parse("# synthetic\n127.0.0.1 localhost\n0.0.0.0 ads.test tracker.test # c\n::1 ip6-localhost\n0.0.0.0 not_valid..x\n");
        assert_eq!(p.report.entries, 2);
        assert_eq!(p.report.invalid, 1);
        assert!(p.set.matches("ads.test").is_some());
        assert!(p.set.matches("sub.ads.test").is_none());
    }

    #[test]
    fn domain_list_format() {
        let p = parse("ads.test\n*.wild.test\nTRACK.test.\nbad domain here\n");
        assert_eq!(p.report.entries, 3);
        assert_eq!(p.report.invalid, 1);
        assert!(p.set.matches("track.test").is_some());
        assert!(p.set.matches("x.wild.test").is_some());
        assert!(p.set.matches("wild.test").is_none());
    }

    #[test]
    fn adblock_format() {
        let p = parse("[Adblock Plus 2.0]\n! comment\n||ads.test^\n||imp.test^$important\n@@||ok.ads.test^\n||x.test/path\nexample.test##.banner\n||y.test^$script\n");
        assert_eq!(p.report.entries, 2);
        assert_eq!(p.report.exceptions, 1);
        assert_eq!(p.report.unsupported, 3);
        assert!(p.set.matches("deep.ads.test").is_some());
        assert!(p.exceptions.matches("ok.ads.test").is_some());
    }

    #[test]
    fn format_check_rejects_html_and_garbage() {
        let html = "<!DOCTYPE html><html><body>Not found</body></html>";
        assert_eq!(
            check_format(html, &parse(html)).unwrap_err().code,
            "list_format"
        );
        assert_eq!(check_format("", &parse("")).unwrap_err().code, "list_empty");
        let junk = "a b c\nd e f\ng h i\nok.test\n";
        assert_eq!(
            check_format(junk, &parse(junk)).unwrap_err().code,
            "list_format"
        );
        let good = "ads.test\ntrack.test\n";
        check_format(good, &parse(good)).unwrap();
    }

    #[test]
    fn decisions_follow_precedence() {
        let mut f = Filters::default();
        f.lists.push(CompiledList {
            id: "ads".into(),
            name: "Ads".into(),
            kind: ListKind::Block,
            category: Category::Ads,
            parsed: parse("||ads.test^\n@@||fine.ads.test^\n"),
        });
        f.lists.push(CompiledList {
            id: "trk".into(),
            name: "Tracking".into(),
            kind: ListKind::Block,
            category: Category::Tracking,
            parsed: parse("metrics.test\n"),
        });
        f.user_allow.insert_rule("good.ads.test");
        f.user_block.insert_rule("mine.test");
        let all = [Category::Ads, Category::Tracking];
        assert!(
            matches!(f.decide("x.ads.test", &all), Decision::Blocked { ref by, .. } if by == "ads")
        );
        assert!(matches!(
            f.decide("good.ads.test", &all),
            Decision::Allowed { .. }
        ));
        assert_eq!(f.decide("fine.ads.test", &all), Decision::None);
        assert!(
            matches!(f.decide("a.mine.test", &[]), Decision::Blocked { ref by, .. } if by == "custom")
        );
        assert_eq!(f.decide("metrics.test", &[Category::Ads]), Decision::None);
        assert!(matches!(
            f.decide("metrics.test", &all),
            Decision::Blocked {
                category: Some(Category::Tracking),
                ..
            }
        ));
        assert_eq!(f.decide("plain.test", &all), Decision::None);
    }
}
