use std::cmp::Ordering;

pub fn parse_semver(s: &str) -> Option<semver::Version> {
    let s = s.trim().trim_start_matches('v').trim_start_matches('=');
    semver::Version::parse(s).ok().or_else(|| {
        let (core, rest) = match s.find(['-', '+']) {
            Some(i) => (&s[..i], &s[i..]),
            None => (s, ""),
        };
        let parts: Vec<&str> = core.split('.').collect();
        if parts.is_empty()
            || parts.len() > 3
            || parts
                .iter()
                .any(|p| p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()))
        {
            return None;
        }
        let mut c: Vec<&str> = parts.clone();
        while c.len() < 3 {
            c.push("0");
        }
        semver::Version::parse(&format!("{}{rest}", c.join("."))).ok()
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pep440 {
    epoch: u64,
    release: Vec<u64>,
    pre: Option<(u8, u64)>,
    post: Option<u64>,
    dev: Option<u64>,
}

pub fn parse_pep440(s: &str) -> Option<Pep440> {
    let s = s.trim().to_ascii_lowercase();
    let s = s.trim_start_matches('v');
    let s = s.split('+').next()?;
    let (epoch, rest) = match s.split_once('!') {
        Some((e, r)) => (e.parse().ok()?, r),
        None => (0, s),
    };
    let b = rest.as_bytes();
    let mut i = 0;
    let mut release = Vec::new();
    loop {
        let st = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        if st == i {
            return None;
        }
        release.push(rest[st..i].parse().ok()?);
        if i + 1 < b.len() && b[i] == b'.' && b[i + 1].is_ascii_digit() {
            i += 1;
        } else {
            break;
        }
    }
    let mut v = Pep440 {
        epoch,
        release,
        pre: None,
        post: None,
        dev: None,
    };
    let tail = &rest[i..];
    let mut t = tail;
    let num = |t: &mut &str| -> u64 {
        let tt = t.trim_start_matches(['.', '-', '_']);
        let end = tt.find(|c: char| !c.is_ascii_digit()).unwrap_or(tt.len());
        let n = tt[..end].parse().unwrap_or(0);
        *t = &tt[end..];
        n
    };
    let pre_tags: [(&str, u8); 7] = [
        ("alpha", 0),
        ("beta", 1),
        ("preview", 2),
        ("pre", 2),
        ("rc", 2),
        ("a", 0),
        ("b", 1),
    ];
    let tt = t.trim_start_matches(['.', '-', '_']);
    if let Some((tag, rank)) = pre_tags
        .iter()
        .find(|(tag, _)| tt.starts_with(tag))
        .copied()
        .or_else(|| tt.starts_with('c').then_some(("c", 2)))
    {
        t = &tt[tag.len()..];
        v.pre = Some((rank, num(&mut t)));
    }
    let tt = t.trim_start_matches(['.', '-', '_']);
    if let Some(x) = tt
        .strip_prefix("post")
        .or_else(|| tt.strip_prefix("rev"))
        .or_else(|| tt.strip_prefix('r'))
    {
        t = x;
        v.post = Some(num(&mut t));
    } else if t.starts_with('-') && t[1..].chars().next().is_some_and(|c| c.is_ascii_digit()) {
        v.post = Some(num(&mut t));
    }
    let tt = t.trim_start_matches(['.', '-', '_']);
    if let Some(x) = tt.strip_prefix("dev") {
        t = x;
        v.dev = Some(num(&mut t));
    }
    if !t.trim_start_matches(['.', '-', '_']).is_empty() {
        return None;
    }
    Some(v)
}

impl Ord for Pep440 {
    fn cmp(&self, o: &Self) -> Ordering {
        let trim = |r: &[u64]| {
            let mut v = r.to_vec();
            while v.len() > 1 && v.last() == Some(&0) {
                v.pop();
            }
            v
        };
        let pre_key = |p: &Pep440| -> (i8, u8, u64) {
            match (p.pre, p.post, p.dev) {
                (None, None, Some(_)) => (-1, 0, 0),
                (None, _, _) => (1, 0, 0),
                (Some((r, n)), _, _) => (0, r, n),
            }
        };
        let post_key = |p: &Pep440| p.post.map(|n| (1, n)).unwrap_or((0, 0));
        let dev_key = |p: &Pep440| p.dev.map(|n| (0, n)).unwrap_or((1, 0));
        self.epoch
            .cmp(&o.epoch)
            .then_with(|| trim(&self.release).cmp(&trim(&o.release)))
            .then_with(|| pre_key(self).cmp(&pre_key(o)))
            .then_with(|| post_key(self).cmp(&post_key(o)))
            .then_with(|| dev_key(self).cmp(&dev_key(o)))
    }
}

impl PartialOrd for Pep440 {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scheme {
    Semver,
    Pep440,
}

pub fn scheme(ecosystem: &str) -> Scheme {
    if ecosystem.eq_ignore_ascii_case("pypi") {
        Scheme::Pep440
    } else {
        Scheme::Semver
    }
}

pub fn cmp(scheme: Scheme, a: &str, b: &str) -> Option<Ordering> {
    match scheme {
        Scheme::Semver => Some(parse_semver(a)?.cmp_precedence(&parse_semver(b)?)),
        Scheme::Pep440 => Some(parse_pep440(a)?.cmp(&parse_pep440(b)?)),
    }
}

pub fn valid(scheme: Scheme, v: &str) -> bool {
    match scheme {
        Scheme::Semver => parse_semver(v).is_some(),
        Scheme::Pep440 => parse_pep440(v).is_some(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Ordering::*;
    #[test]
    fn semver_order() {
        assert_eq!(cmp(Scheme::Semver, "1.0.0-alpha", "1.0.0"), Some(Less));
        assert_eq!(cmp(Scheme::Semver, "1.2", "1.2.0"), Some(Equal));
        assert_eq!(cmp(Scheme::Semver, "v2.0.0", "1.9.9"), Some(Greater));
        assert_eq!(cmp(Scheme::Semver, "1.0.0+build1", "1.0.0"), Some(Equal));
        assert_eq!(
            cmp(Scheme::Semver, "1.0.0-rc.10", "1.0.0-rc.9"),
            Some(Greater)
        );
        assert_eq!(cmp(Scheme::Semver, "x", "1"), None);
    }
    #[test]
    fn pep440_order() {
        let order = [
            "1.0.dev1",
            "1.0a1",
            "1.0a2.dev1",
            "1.0a2",
            "1.0b1",
            "1.0rc1",
            "1.0",
            "1.0.post1.dev0",
            "1.0.post1",
            "1.0.1",
            "1.1",
            "2!0.1",
        ];
        for w in order.windows(2) {
            assert_eq!(
                cmp(Scheme::Pep440, w[0], w[1]),
                Some(Less),
                "{} < {}",
                w[0],
                w[1]
            );
        }
        assert_eq!(cmp(Scheme::Pep440, "1.0", "1.0.0"), Some(Equal));
        assert_eq!(cmp(Scheme::Pep440, "1.0-1", "1.0.post1"), Some(Equal));
        assert_eq!(cmp(Scheme::Pep440, "1.0RC1", "1.0rc1"), Some(Equal));
        assert!(parse_pep440("1.0+local.7").is_some());
        assert!(parse_pep440("not a version").is_none());
    }
}
