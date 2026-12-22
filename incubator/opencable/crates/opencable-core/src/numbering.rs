use crate::analysis::natural_cmp;
use crate::model::{Cable, Project};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Default)]
pub struct Ctx {
    pub sys: String,
    pub cat: String,
    pub from: String,
    pub to: String,
    pub ty: String,
}

impl Ctx {
    pub fn of(p: &Project, c: &Cable) -> Ctx {
        let t = p.cable_type(&c.type_id);
        Ctx {
            sys: c.system.clone(),
            cat: t.map(|t| t.category.clone()).unwrap_or_default(),
            from: p.equip(&c.from).map(|e| e.tag.clone()).unwrap_or_default(),
            to: p.equip(&c.to).map(|e| e.tag.clone()).unwrap_or_default(),
            ty: t.map(|t| t.name.clone()).unwrap_or_default(),
        }
    }
}

pub fn render(pattern: &str, ctx: &Ctx, n: Option<u32>) -> String {
    let mut out = String::new();
    let mut rest = pattern;
    while let Some(i) = rest.find('{') {
        out.push_str(&rest[..i]);
        let tail = &rest[i + 1..];
        let Some(j) = tail.find('}') else {
            out.push_str(&rest[i..]);
            return out;
        };
        let tok = &tail[..j];
        let (name, fmt) = tok.split_once(':').unwrap_or((tok, ""));
        match name {
            "sys" => out.push_str(ctx.sys.trim()),
            "cat" => out.push_str(ctx.cat.trim()),
            "from" => out.push_str(ctx.from.trim()),
            "to" => out.push_str(ctx.to.trim()),
            "type" => out.push_str(ctx.ty.trim()),
            "n" => match n {
                Some(n) => {
                    let w: usize = fmt.trim_start_matches('0').parse().unwrap_or(0).min(9);
                    out.push_str(&format!("{n:0w$}"));
                }
                None => out.push('\u{1}'),
            },
            _ => {
                out.push('{');
                out.push_str(tok);
                out.push('}');
            }
        }
        rest = &tail[j + 1..];
    }
    out.push_str(rest);
    out
}

pub struct Numberer {
    pattern: String,
    start: u32,
    taken: HashSet<String>,
    next: HashMap<String, u32>,
}

impl Numberer {
    pub fn new(p: &Project, except: &HashSet<String>) -> Numberer {
        Numberer {
            pattern: p.settings.numbering.pattern.clone(),
            start: p.settings.numbering.start,
            taken: p
                .cables
                .iter()
                .filter(|c| !except.contains(&c.id))
                .map(|c| c.tag.to_lowercase())
                .collect(),
            next: HashMap::new(),
        }
    }

    pub fn next(&mut self, ctx: &Ctx) -> String {
        let key = render(&self.pattern, ctx, None);
        let mut n = *self.next.get(&key).unwrap_or(&self.start);
        loop {
            let tag = render(&self.pattern, ctx, Some(n));
            n += 1;
            if self.taken.insert(tag.to_lowercase()) {
                self.next.insert(key, n);
                return tag;
            }
        }
    }
}

pub fn next_tag(p: &Project, c: &Cable) -> String {
    Numberer::new(p, &HashSet::new()).next(&Ctx::of(p, c))
}

pub fn renumber(p: &mut Project, ids: &[String]) -> Vec<(String, String, String)> {
    let set: HashSet<String> = ids.iter().cloned().collect();
    let mut idx: Vec<usize> = (0..p.cables.len())
        .filter(|&i| set.contains(&p.cables[i].id))
        .collect();
    idx.sort_by(|&a, &b| {
        let (x, y) = (&p.cables[a], &p.cables[b]);
        natural_cmp(&x.system, &y.system).then(a.cmp(&b))
    });
    let mut n = Numberer::new(p, &set);
    let ctxs: Vec<Ctx> = idx.iter().map(|&i| Ctx::of(p, &p.cables[i])).collect();
    let mut out = Vec::new();
    for (k, &i) in idx.iter().enumerate() {
        let tag = n.next(&ctxs[k]);
        let c = &mut p.cables[i];
        if c.tag != tag {
            out.push((c.id.clone(), c.tag.clone(), tag.clone()));
            c.tag = tag;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_tokens_and_padding() {
        let ctx = Ctx {
            sys: "L".into(),
            cat: "power".into(),
            from: "=HV1".into(),
            to: "=UV2".into(),
            ty: "T".into(),
        };
        assert_eq!(render("W{sys}-{n:03}", &ctx, Some(7)), "WL-007");
        assert_eq!(render("{from}/{to}.{n}", &ctx, Some(12)), "=HV1/=UV2.12");
        assert_eq!(render("{x}{n:2}", &ctx, Some(3)), "{x}03");
    }
}
