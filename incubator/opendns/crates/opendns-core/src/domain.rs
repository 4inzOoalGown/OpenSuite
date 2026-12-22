use std::collections::HashSet;

pub fn normalize(s: &str) -> Option<String> {
    let s = s.trim().trim_end_matches('.');
    if s.is_empty() || s.len() > 253 {
        return None;
    }
    let lower = s.to_ascii_lowercase();
    for label in lower.split('.') {
        if label.is_empty() || label.len() > 63 {
            return None;
        }
        if !label
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
        {
            return None;
        }
        if label.starts_with('-') || label.ends_with('-') {
            return None;
        }
    }
    Some(lower)
}

pub fn is_listable(name: &str) -> bool {
    name.contains('.') && !name.bytes().all(|b| b.is_ascii_digit() || b == b'.')
}

pub fn parents(name: &str) -> impl Iterator<Item = &str> {
    name.match_indices('.').map(move |(i, _)| &name[i + 1..])
}

#[derive(Debug, Default, Clone)]
pub struct DomainSet {
    exact: HashSet<Box<str>>,
    with_subs: HashSet<Box<str>>,
    subs_only: HashSet<Box<str>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pattern {
    Exact,
    WithSubdomains,
    SubdomainsOnly,
}

impl DomainSet {
    pub fn insert(&mut self, name: &str, p: Pattern) {
        let v: Box<str> = name.into();
        match p {
            Pattern::Exact => self.exact.insert(v),
            Pattern::WithSubdomains => self.with_subs.insert(v),
            Pattern::SubdomainsOnly => self.subs_only.insert(v),
        };
    }

    pub fn insert_rule(&mut self, rule: &str) -> bool {
        match parse_rule(rule) {
            Some((n, p)) => {
                self.insert(&n, p);
                true
            }
            None => false,
        }
    }

    pub fn len(&self) -> usize {
        self.exact.len() + self.with_subs.len() + self.subs_only.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn below<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a str> + 'a {
        let sub = move |n: &&str| {
            n.strip_suffix(name)
                .is_some_and(|rest| rest.len() > 1 && rest.ends_with('.'))
        };
        self.exact
            .iter()
            .chain(&self.with_subs)
            .chain(&self.subs_only)
            .map(|n| &**n)
            .filter(sub)
    }

    pub fn matches(&self, name: &str) -> Option<String> {
        if self.exact.contains(name) || self.with_subs.contains(name) {
            return Some(name.to_string());
        }
        for p in parents(name) {
            if self.with_subs.contains(p) {
                return Some(p.to_string());
            }
            if self.subs_only.contains(p) {
                return Some(format!("*.{p}"));
            }
        }
        None
    }
}

pub fn parse_rule(rule: &str) -> Option<(String, Pattern)> {
    let r = rule.trim();
    if let Some(rest) = r.strip_prefix("*.") {
        return normalize(rest).map(|n| (n, Pattern::SubdomainsOnly));
    }
    if let Some(rest) = r.strip_prefix("||") {
        let rest = rest.strip_suffix('^').unwrap_or(rest);
        return normalize(rest).map(|n| (n, Pattern::WithSubdomains));
    }
    if let Some(rest) = r.strip_prefix('.') {
        return normalize(rest).map(|n| (n, Pattern::WithSubdomains));
    }
    normalize(r).map(|n| (n, Pattern::WithSubdomains))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_names() {
        assert_eq!(
            normalize("Ads.Example.COM.").as_deref(),
            Some("ads.example.com")
        );
        assert_eq!(
            normalize("_dmarc.example.com").as_deref(),
            Some("_dmarc.example.com")
        );
        assert!(normalize("bad..name").is_none());
        assert!(normalize("-x.com").is_none());
        assert!(normalize("exämple.com").is_none());
        assert!(normalize(&"a".repeat(64)).is_none());
        assert!(normalize("").is_none());
    }

    #[test]
    fn set_patterns() {
        let mut s = DomainSet::default();
        s.insert("exact.test", Pattern::Exact);
        s.insert("tree.test", Pattern::WithSubdomains);
        s.insert("wild.test", Pattern::SubdomainsOnly);
        assert!(s.matches("exact.test").is_some());
        assert!(s.matches("a.exact.test").is_none());
        assert_eq!(s.matches("tree.test").as_deref(), Some("tree.test"));
        assert_eq!(s.matches("x.y.tree.test").as_deref(), Some("tree.test"));
        assert!(s.matches("wild.test").is_none());
        assert_eq!(s.matches("a.wild.test").as_deref(), Some("*.wild.test"));
        assert!(s.matches("othertree.test").is_none());
    }

    #[test]
    fn user_rules() {
        assert_eq!(
            parse_rule("||Ads.Test^"),
            Some(("ads.test".into(), Pattern::WithSubdomains))
        );
        assert_eq!(
            parse_rule("*.cdn.test"),
            Some(("cdn.test".into(), Pattern::SubdomainsOnly))
        );
        assert_eq!(
            parse_rule("track.test"),
            Some(("track.test".into(), Pattern::WithSubdomains))
        );
        assert!(parse_rule("not a domain").is_none());
    }
}
