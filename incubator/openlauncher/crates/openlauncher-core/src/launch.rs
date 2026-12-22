use crate::env::Os;
use crate::stores::Launch;
use serde::Serialize;
use std::path::Path;

pub fn split_args(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut started = false;
    for c in s.chars() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => cur.push(c),
            None if c == '"' || c == '\'' => {
                quote = Some(c);
                started = true;
            }
            None if c.is_whitespace() => {
                if started {
                    out.push(std::mem::take(&mut cur));
                    started = false;
                }
            }
            None => {
                cur.push(c);
                started = true;
            }
        }
    }
    if started {
        out.push(cur);
    }
    out
}

pub fn quote(a: &str) -> String {
    if !a.is_empty()
        && !a.chars().any(|c| {
            c.is_whitespace()
                || matches!(
                    c,
                    '"' | '\''
                        | '&'
                        | '|'
                        | ';'
                        | '<'
                        | '>'
                        | '('
                        | ')'
                        | '$'
                        | '`'
                        | '^'
                        | '%'
                        | '!'
                )
        })
    {
        return a.to_string();
    }
    if a.contains('"') && !a.contains('\'') {
        format!("'{a}'")
    } else {
        format!("\"{}\"", a.replace('"', "\\\""))
    }
}

pub fn display(program: &str, args: &[String]) -> String {
    std::iter::once(program)
        .chain(args.iter().map(String::as_str))
        .map(quote)
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn opener(os: Os, target: &str) -> (String, Vec<String>) {
    match os {
        Os::Windows => (
            "rundll32.exe".into(),
            vec!["url.dll,FileProtocolHandler".into(), target.into()],
        ),
        Os::Macos => ("open".into(), vec![target.into()]),
        Os::Linux => ("xdg-open".into(), vec![target.into()]),
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Plan {
    pub kind: &'static str,
    pub program: String,
    pub args: Vec<String>,
    pub cwd: Option<String>,
    pub display: String,
    pub url: Option<String>,
    pub tracked: bool,
    pub needs_confirm: bool,
    pub fingerprint: String,
    pub reason: Option<String>,
    pub warnings: Vec<String>,
}

fn fingerprint(program: &str, args: &[String], cwd: Option<&str>) -> String {
    serde_json::json!([program, args, cwd]).to_string()
}

fn ext(p: &str) -> String {
    Path::new(p)
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default()
}

pub fn strip_field_codes(exec: &str) -> Vec<String> {
    split_args(exec)
        .into_iter()
        .filter_map(|a| {
            if a.len() == 2 && a.starts_with('%') {
                return (a == "%%").then(|| "%".to_string());
            }
            Some(a.replace("%%", "%"))
        })
        .collect()
}

pub fn desktop_exec(text: &str) -> Option<(Vec<String>, Option<String>)> {
    let mut in_entry = false;
    let mut exec = None;
    let mut path = None;
    for line in text.lines() {
        let l = line.trim();
        if l.starts_with('[') {
            in_entry = l == "[Desktop Entry]";
            continue;
        }
        if !in_entry {
            continue;
        }
        if let Some(v) = l.strip_prefix("Exec=") {
            exec = Some(v.trim().to_string());
        } else if let Some(v) = l.strip_prefix("Path=") {
            path = Some(v.trim().to_string()).filter(|x| !x.is_empty());
        }
    }
    let argv = strip_field_codes(&exec?);
    (!argv.is_empty()).then_some((argv, path))
}

fn plan_exec(program: &str, args: &[String], cwd: Option<&str>, os: Os) -> Plan {
    let mut warnings = Vec::new();
    let e = ext(program);
    let (prog, argv, cwd, tracked) = match (os, e.as_str()) {
        (Os::Windows, "lnk" | "url") => {
            let (p, a) = opener(os, program);
            (p, a, cwd.map(String::from), false)
        }
        (Os::Linux, "desktop") => {
            match std::fs::read_to_string(program)
                .ok()
                .as_deref()
                .and_then(desktop_exec)
            {
                Some((mut argv, path)) => {
                    let p = argv.remove(0);
                    argv.extend(args.iter().cloned());
                    (p, argv, path.or(cwd.map(String::from)), true)
                }
                None => {
                    warnings.push("desktop_unreadable".into());
                    (
                        program.to_string(),
                        args.to_vec(),
                        cwd.map(String::from),
                        true,
                    )
                }
            }
        }
        (Os::Macos, "app") => {
            let mut a = vec!["-W".to_string(), "-a".to_string(), program.to_string()];
            if !args.is_empty() {
                a.push("--args".into());
                a.extend(args.iter().cloned());
            }
            ("open".to_string(), a, cwd.map(String::from), true)
        }
        _ => (
            program.to_string(),
            args.to_vec(),
            cwd.map(String::from),
            true,
        ),
    };
    let p = Path::new(program);
    if p.is_absolute() && !p.exists() {
        warnings.push("program_missing".into());
    }
    if let Some(c) = &cwd {
        if !Path::new(c).is_dir() {
            warnings.push("cwd_missing".into());
        }
    }
    Plan {
        kind: "exec",
        display: display(&prog, &argv),
        fingerprint: fingerprint(&prog, &argv, cwd.as_deref()),
        program: prog,
        args: argv,
        cwd,
        url: None,
        tracked,
        needs_confirm: true,
        reason: None,
        warnings,
    }
}

pub fn plan(launch: &Launch, os: Os) -> Plan {
    match launch {
        Launch::Url { url } => {
            let (program, args) = opener(os, url);
            Plan {
                kind: "url",
                display: display(&program, &args),
                fingerprint: fingerprint(&program, &args, None),
                program,
                args,
                cwd: None,
                url: Some(url.clone()),
                tracked: false,
                needs_confirm: false,
                reason: None,
                warnings: Vec::new(),
            }
        }
        Launch::Exec { program, args, cwd } => plan_exec(program, args, cwd.as_deref(), os),
        Launch::None { reason } => Plan {
            kind: "none",
            program: String::new(),
            args: Vec::new(),
            cwd: None,
            display: String::new(),
            url: None,
            tracked: false,
            needs_confirm: false,
            fingerprint: String::new(),
            reason: Some(reason.clone()),
            warnings: Vec::new(),
        },
    }
}

pub trait Child: Send {
    fn wait(&mut self) -> std::io::Result<Option<i32>>;
    fn id(&self) -> u32;
}

pub trait Spawner: Send + Sync {
    fn spawn(&self, plan: &Plan) -> std::io::Result<Box<dyn Child>>;
}

pub struct SystemSpawner;

struct SysChild(std::process::Child);

impl Child for SysChild {
    fn wait(&mut self) -> std::io::Result<Option<i32>> {
        self.0.wait().map(|s| s.code())
    }
    fn id(&self) -> u32 {
        self.0.id()
    }
}

impl Spawner for SystemSpawner {
    fn spawn(&self, plan: &Plan) -> std::io::Result<Box<dyn Child>> {
        use std::process::{Command, Stdio};
        let mut c = Command::new(&plan.program);
        c.args(&plan.args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if let Some(d) = plan.cwd.as_deref().filter(|d| Path::new(d).is_dir()) {
            c.current_dir(d);
        }
        Ok(Box::new(SysChild(c.spawn()?)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_and_quote() {
        assert_eq!(split_args(""), Vec::<String>::new());
        assert_eq!(
            split_args(r#"-w 1920  --name "Big Map" 'a "b"' C:\Games\x """#),
            vec![
                "-w",
                "1920",
                "--name",
                "Big Map",
                "a \"b\"",
                "C:\\Games\\x",
                ""
            ]
        );
        assert_eq!(quote("plain"), "plain");
        assert_eq!(quote("two words"), "\"two words\"");
        assert_eq!(quote(""), "\"\"");
        assert_eq!(quote("a\"b"), "'a\"b'");
        assert_eq!(
            display("/opt/g/run", &["-x".into(), "a b".into()]),
            "/opt/g/run -x \"a b\""
        );
    }

    #[test]
    fn desktop_files() {
        let t = "[Desktop Entry]\nName=X\nExec=env FOO=1 /opt/x/run %U --fast 100%%\nPath=/opt/x\n[Desktop Action new]\nExec=other\n";
        let (argv, path) = desktop_exec(t).unwrap();
        assert_eq!(argv, vec!["env", "FOO=1", "/opt/x/run", "--fast", "100%"]);
        assert_eq!(path.as_deref(), Some("/opt/x"));
        assert!(desktop_exec("[Desktop Entry]\nName=Y\n").is_none());
    }
}
