use crate::ocr::{parse_hocr, parse_tsv, OcrPage};
use crate::{Error, Result};
use serde::Serialize;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Searched {
    pub path: String,
    pub exists: bool,
    pub source: &'static str,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EngineInfo {
    pub found: bool,
    pub path: Option<String>,
    pub source: Option<&'static str>,
    pub version: Option<String>,
    pub major: Option<u32>,
    pub langs: Vec<String>,
    pub osd: bool,
    pub tessdata: Option<String>,
    pub searched: Vec<Searched>,
    pub problem: Option<String>,
}

pub fn exe_name() -> &'static str {
    if cfg!(windows) {
        "tesseract.exe"
    } else {
        "tesseract"
    }
}

pub fn default_locations() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if cfg!(windows) {
        for var in ["ProgramFiles", "ProgramW6432", "ProgramFiles(x86)"] {
            if let Some(p) = std::env::var_os(var) {
                v.push(PathBuf::from(p).join("Tesseract-OCR").join("tesseract.exe"));
            }
        }
        v.push(PathBuf::from(
            r"C:\Program Files\Tesseract-OCR\tesseract.exe",
        ));
        if let Some(p) = std::env::var_os("LOCALAPPDATA") {
            v.push(
                PathBuf::from(p)
                    .join("Programs")
                    .join("Tesseract-OCR")
                    .join("tesseract.exe"),
            );
        }
    } else if cfg!(target_os = "macos") {
        v.push(PathBuf::from("/opt/homebrew/bin/tesseract"));
        v.push(PathBuf::from("/usr/local/bin/tesseract"));
        v.push(PathBuf::from("/opt/local/bin/tesseract"));
    } else {
        v.push(PathBuf::from("/usr/bin/tesseract"));
        v.push(PathBuf::from("/usr/local/bin/tesseract"));
    }
    let mut seen = Vec::new();
    v.retain(|p| {
        let k = p.to_string_lossy().to_lowercase();
        if seen.contains(&k) {
            false
        } else {
            seen.push(k);
            true
        }
    });
    v
}

pub fn candidates(configured: Option<&Path>) -> Vec<(PathBuf, &'static str)> {
    if let Some(p) = configured {
        return vec![(p.to_path_buf(), "configured")];
    }
    let mut v: Vec<(PathBuf, &'static str)> = Vec::new();
    if let Some(path) = std::env::var_os("PATH") {
        for d in std::env::split_paths(&path) {
            if d.as_os_str().is_empty() {
                continue;
            }
            v.push((d.join(exe_name()), "path"));
        }
    }
    for p in default_locations() {
        if !v.iter().any(|(q, _)| q == &p) {
            v.push((p, "default_folder"));
        }
    }
    v
}

pub fn command(exe: &Path) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(exe);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    if std::env::var_os("OMP_THREAD_LIMIT").is_none() {
        c.env("OMP_THREAD_LIMIT", "1");
    }
    c.stdin(Stdio::null());
    c
}

fn output(exe: &Path, args: &[&str]) -> Result<String> {
    let out = command(exe)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| {
            Error::new(
                "engine_failed",
                format!("{} could not be started: {e}", exe.display()),
            )
            .with("path", exe.display().to_string())
            .with("detail", e.to_string())
        })?;
    let mut s = String::from_utf8_lossy(&out.stdout).into_owned();
    s.push('\n');
    s.push_str(&String::from_utf8_lossy(&out.stderr));
    if !out.status.success() {
        return Err(Error::new(
            "engine_failed",
            format!("{} {}: {}", exe.display(), args.join(" "), s.trim()),
        )
        .with("path", exe.display().to_string())
        .with("detail", s.trim().chars().take(400).collect::<String>()));
    }
    Ok(s)
}

pub fn parse_version(s: &str) -> Option<(String, u32)> {
    let line = s
        .lines()
        .find(|l| l.trim_start().to_lowercase().starts_with("tesseract"))?;
    let v = line
        .split_whitespace()
        .nth(1)?
        .trim_start_matches(['v', 'V'])
        .to_string();
    let major = v.split('.').next()?.parse().ok()?;
    Some((v, major))
}

pub fn parse_langs(s: &str) -> (Vec<String>, Option<String>) {
    let mut langs = Vec::new();
    let mut dir = None;
    let mut started = false;
    for l in s.lines() {
        let t = l.trim();
        if t.starts_with("List of available languages") {
            started = true;
            dir = t.split('"').nth(1).map(str::to_string);
            continue;
        }
        if started && !t.is_empty() && valid_lang(t) {
            langs.push(t.to_string());
        }
    }
    langs.sort();
    langs.dedup();
    (langs, dir)
}

pub fn valid_lang(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '/')
        && !s.starts_with('-')
}

pub fn detect(configured: Option<&Path>) -> EngineInfo {
    let mut info = EngineInfo {
        found: false,
        path: None,
        source: None,
        version: None,
        major: None,
        langs: vec![],
        osd: false,
        tessdata: None,
        searched: vec![],
        problem: None,
    };
    for (p, source) in candidates(configured) {
        let exists = p.is_file();
        info.searched.push(Searched {
            path: p.display().to_string(),
            exists,
            source,
        });
        if !exists || info.found {
            continue;
        }
        match output(&p, &["--version"]).map(|s| parse_version(&s)) {
            Ok(Some((v, major))) => {
                info.found = true;
                info.path = Some(p.display().to_string());
                info.source = Some(source);
                info.version = Some(v);
                info.major = Some(major);
                match output(&p, &["--list-langs"]) {
                    Ok(s) => {
                        let (langs, dir) = parse_langs(&s);
                        info.osd = langs.iter().any(|l| l == "osd");
                        info.langs = langs
                            .into_iter()
                            .filter(|l| l != "osd" && l != "equ")
                            .collect();
                        info.tessdata = dir;
                        if info.langs.is_empty() {
                            info.problem = Some("no_languages".into());
                        }
                    }
                    Err(e) => info.problem = Some(format!("list_langs_failed:{}", e.message)),
                }
                if major < 4 {
                    info.problem = Some("too_old".into());
                }
            }
            Ok(None) => info.problem = Some(format!("not_tesseract:{}", p.display())),
            Err(e) => info.problem = Some(format!("start_failed:{}", e.message)),
        }
    }
    if !info.found && info.problem.is_none() {
        info.problem = Some(
            if configured.is_some() {
                "configured_missing"
            } else {
                "not_installed"
            }
            .into(),
        );
    }
    info
}

#[derive(Debug, Clone, PartialEq)]
pub struct RunOptions {
    pub langs: Vec<String>,
    pub psm: u32,
    pub dpi: u32,
    pub timeout: Duration,
}

pub fn run_tool(
    exe: &Path,
    args: &[String],
    cancel: &AtomicBool,
    timeout: Duration,
) -> Result<(String, String)> {
    let mut child = command(exe)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| {
            Error::new(
                "engine_failed",
                format!("{} could not be started: {e}", exe.display()),
            )
            .with("detail", e.to_string())
        })?;
    let mut so = child.stdout.take();
    let mut se = child.stderr.take();
    let t_out = std::thread::spawn(move || {
        let mut s = String::new();
        if let Some(o) = so.as_mut() {
            let _ = o.read_to_string(&mut s);
        }
        s
    });
    let t_err = std::thread::spawn(move || {
        let mut s = String::new();
        if let Some(o) = se.as_mut() {
            let _ = o.read_to_string(&mut s);
        }
        s
    });
    let start = Instant::now();
    let status = loop {
        if cancel.load(Ordering::SeqCst) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(Error::new("cancelled", "recognition was cancelled"));
        }
        if start.elapsed() > timeout {
            let _ = child.kill();
            let _ = child.wait();
            return Err(Error::new(
                "engine_timeout",
                format!("Tesseract did not finish within {} s", timeout.as_secs()),
            )
            .with("seconds", timeout.as_secs()));
        }
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) => std::thread::sleep(Duration::from_millis(15)),
            Err(e) => {
                return Err(Error::new("engine_failed", e.to_string()).with("detail", e.to_string()))
            }
        }
    };
    let out = t_out.join().unwrap_or_default();
    let err = t_err.join().unwrap_or_default();
    if !status.success() {
        let detail: String = err.trim().chars().take(600).collect();
        return Err(Error::new(
            "engine_failed",
            format!("Tesseract failed ({status}): {detail}"),
        )
        .with("detail", detail));
    }
    Ok((out, err))
}

pub fn recognize(
    exe: &Path,
    input: &Path,
    work: &Path,
    opts: &RunOptions,
    cancel: &AtomicBool,
) -> Result<(OcrPage, String)> {
    if opts.langs.is_empty() || !opts.langs.iter().all(|l| valid_lang(l)) {
        return Err(Error::invalid("langs", "invalid language list"));
    }
    let base = work.join("ocr");
    let mut args = vec![
        input.display().to_string(),
        base.display().to_string(),
        "-l".into(),
        opts.langs.join("+"),
        "--psm".into(),
        opts.psm.to_string(),
        "--dpi".into(),
        opts.dpi.to_string(),
    ];
    args.push("hocr".into());
    args.push("tsv".into());
    let (_, stderr) = run_tool(exe, &args, cancel, opts.timeout)?;
    let hocr = std::fs::read_to_string(base.with_extension("hocr"));
    let page = match hocr.as_deref().map(parse_hocr) {
        Ok(Ok(p)) => p,
        _ => {
            let tsv_path = base.with_extension("tsv");
            let tsv = std::fs::read_to_string(&tsv_path).map_err(|e| Error::io(&tsv_path, &e))?;
            parse_tsv(&tsv)?
        }
    };
    Ok((page, stderr))
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Osd {
    pub rotate: Option<u32>,
    pub confidence: Option<f32>,
    pub note: Option<String>,
}

pub fn parse_osd(s: &str) -> Osd {
    let mut o = Osd {
        rotate: None,
        confidence: None,
        note: None,
    };
    for l in s.lines() {
        let mut it = l.splitn(2, ':');
        let (k, v) = (
            it.next().unwrap_or("").trim(),
            it.next().unwrap_or("").trim(),
        );
        match k {
            "Rotate" => o.rotate = v.parse::<u32>().ok().map(|r| (r / 90) % 4),
            "Orientation confidence" => o.confidence = v.parse().ok(),
            _ => {}
        }
    }
    if o.rotate.is_none() {
        o.note = Some(
            if s.contains("Too few characters") {
                "too_few_characters"
            } else {
                "no_result"
            }
            .into(),
        );
    }
    o
}

pub fn detect_orientation(exe: &Path, input: &Path, dpi: u32, cancel: &AtomicBool) -> Result<Osd> {
    let args = vec![
        input.display().to_string(),
        "-".into(),
        "--psm".into(),
        "0".into(),
        "--dpi".into(),
        dpi.to_string(),
    ];
    match run_tool(exe, &args, cancel, Duration::from_secs(120)) {
        Ok((out, err)) => Ok(parse_osd(&format!("{out}\n{err}"))),
        Err(e) if e.code == "cancelled" => Err(e),
        Err(e) => {
            let d = e
                .params
                .get("detail")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            Ok(Osd {
                rotate: None,
                confidence: None,
                note: Some(if d.contains("Too few characters") {
                    "too_few_characters".into()
                } else {
                    "osd_failed".to_string()
                }),
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_strings() {
        assert_eq!(
            parse_version("tesseract 5.3.4\n leptonica-1.82.0\n"),
            Some(("5.3.4".into(), 5))
        );
        assert_eq!(
            parse_version("tesseract v5.4.0.20240606\n leptonica-1.84.1"),
            Some(("5.4.0.20240606".into(), 5))
        );
        assert_eq!(
            parse_version("\ntesseract 4.1.1\n"),
            Some(("4.1.1".into(), 4))
        );
        assert_eq!(parse_version("something else"), None);
    }

    #[test]
    fn language_lists() {
        let s = "List of available languages in \"/usr/share/tesseract-ocr/5/tessdata/\" (4):\ndeu\neng\nosd\nscript/Latin\n";
        let (l, d) = parse_langs(s);
        assert_eq!(l, ["deu", "eng", "osd", "script/Latin"]);
        assert_eq!(d.as_deref(), Some("/usr/share/tesseract-ocr/5/tessdata/"));
        let w = "List of available languages in \"C:\\Program Files\\Tesseract-OCR/tessdata/\" (2):\r\neng\r\nosd\r\n";
        assert_eq!(parse_langs(w).0, ["eng", "osd"]);
        assert!(!valid_lang("-c"));
        assert!(!valid_lang("eng deu"));
        assert!(valid_lang("chi_sim"));
    }

    #[test]
    fn osd_output() {
        let o = parse_osd("Page number: 0\nOrientation in degrees: 270\nRotate: 90\nOrientation confidence: 21.52\nScript: Latin\n");
        assert_eq!(o.rotate, Some(1));
        assert_eq!(o.confidence, Some(21.52));
        let o = parse_osd("Too few characters. Skipping this page\n");
        assert_eq!(o.note.as_deref(), Some("too_few_characters"));
    }

    #[test]
    fn configured_path_is_used_alone() {
        let c = candidates(Some(Path::new("/nonexistent/tesseract")));
        assert_eq!(c.len(), 1);
        let info = detect(Some(Path::new("/nonexistent/tesseract")));
        assert!(!info.found);
        assert_eq!(info.problem.as_deref(), Some("configured_missing"));
        assert_eq!(info.searched[0].source, "configured");
    }

    #[test]
    fn windows_default_folder_is_searched() {
        let d = default_locations();
        if cfg!(windows) {
            assert!(d.iter().any(|p| p
                .to_string_lossy()
                .eq_ignore_ascii_case(r"C:\Program Files\Tesseract-OCR\tesseract.exe")));
        } else {
            assert!(!d.is_empty());
        }
    }
}
