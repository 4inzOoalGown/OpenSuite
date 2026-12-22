use super::{CommandConfig, Engine, Request, Suggestion};
use crate::{Error, Result};
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub struct Local {
    pub cfg: CommandConfig,
}

pub fn check(cfg: &CommandConfig) -> Result<()> {
    let p = cfg.program.trim();
    if p.is_empty() {
        return Err(Error::new("not_configured", "no program is configured"));
    }
    let path = Path::new(p);
    if !path.is_absolute() {
        return Err(
            Error::new("not_absolute", "the program path must be absolute").with("path", p),
        );
    }
    if !path.is_file() {
        return Err(Error::new("not_installed", "the program was not found").with("path", p));
    }
    if cfg.args.len() > 32 || cfg.args.iter().any(|a| a.len() > 512 || a.contains('\0')) {
        return Err(Error::invalid(
            "args",
            "at most 32 arguments of at most 512 characters",
        ));
    }
    if !(1..=600).contains(&cfg.timeout_s) {
        return Err(Error::invalid(
            "timeout_s",
            "the timeout must be between 1 and 600 seconds",
        ));
    }
    Ok(())
}

impl Engine for Local {
    fn id(&self) -> &'static str {
        "command"
    }
    fn translate(&self, r: &Request) -> Result<Vec<Suggestion>> {
        check(&self.cfg)?;
        let args: Vec<String> = self
            .cfg
            .args
            .iter()
            .map(|a| a.replace("{src}", r.src).replace("{tgt}", r.tgt))
            .collect();
        let mut input = String::new();
        for t in r.texts {
            input.push_str(&t.replace(['\r', '\n'], " "));
            input.push('\n');
        }
        let program = self.cfg.program.trim();
        let mut child = Command::new(program)
            .args(&args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| {
                Error::new("spawn_failed", format!("{program}: {e}"))
                    .with("path", program)
                    .with("detail", e.to_string())
            })?;
        let mut stdin = child.stdin.take();
        let writer = std::thread::spawn(move || {
            if let Some(s) = stdin.as_mut() {
                let _ = s.write_all(input.as_bytes());
            }
        });
        let mut so = child.stdout.take();
        let reader = std::thread::spawn(move || {
            let mut b = Vec::new();
            if let Some(s) = so.as_mut() {
                let _ = s.take(64 * 1024 * 1024).read_to_end(&mut b);
            }
            b
        });
        let mut se = child.stderr.take();
        let ereader = std::thread::spawn(move || {
            let mut b = Vec::new();
            if let Some(s) = se.as_mut() {
                let _ = s.take(64 * 1024).read_to_end(&mut b);
            }
            b
        });
        let end = Instant::now() + Duration::from_secs(self.cfg.timeout_s);
        let status = loop {
            match child.try_wait() {
                Ok(Some(s)) => break s,
                Ok(None) if Instant::now() >= end => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(Error::new(
                        "timeout",
                        format!("{program} did not finish within {} s", self.cfg.timeout_s),
                    )
                    .with("seconds", self.cfg.timeout_s));
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(20)),
                Err(e) => {
                    return Err(Error::new("spawn_failed", e.to_string())
                        .with("path", program)
                        .with("detail", e.to_string()))
                }
            }
        };
        let _ = writer.join();
        let out = reader.join().unwrap_or_default();
        let err = ereader.join().unwrap_or_default();
        if !status.success() {
            let short: String = String::from_utf8_lossy(&err).chars().take(300).collect();
            return Err(Error::new(
                "command_failed",
                format!("{program} exited with {status}: {short}"),
            )
            .with("code", status.code().unwrap_or(-1))
            .with("detail", short));
        }
        let text = String::from_utf8(out).map_err(|_| {
            Error::new("command_output", "the program output is not UTF-8")
                .with("detail", "not UTF-8")
        })?;
        let lines: Vec<&str> = text.lines().collect();
        if lines.len() != r.texts.len() {
            return Err(Error::new(
                "command_output",
                format!(
                    "the program returned {} lines for {} segments",
                    lines.len(),
                    r.texts.len()
                ),
            )
            .with("detail", format!("{} / {}", lines.len(), r.texts.len())));
        }
        Ok(lines
            .into_iter()
            .map(|l| Suggestion::mt("command", l.trim_end_matches('\r').to_string()))
            .collect())
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn tr() -> Option<String> {
        ["/usr/bin/tr", "/bin/tr"]
            .iter()
            .find(|p| Path::new(p).is_file())
            .map(|s| s.to_string())
    }

    #[test]
    fn runs_without_shell() {
        let Some(tr) = tr() else { return };
        let e = Local {
            cfg: CommandConfig {
                program: tr,
                args: vec!["a-z".into(), "A-Z".into()],
                timeout_s: 10,
            },
        };
        let texts = vec!["hello; rm -rf /".to_string(), "two\nlines $(x)".to_string()];
        let out = e
            .translate(&Request {
                src: "en",
                tgt: "de",
                texts: &texts,
            })
            .unwrap();
        assert_eq!(out[0].target.as_deref(), Some("HELLO; RM -RF /"));
        assert_eq!(out[1].target.as_deref(), Some("TWO LINES $(X)"));
    }

    #[test]
    fn checks_config_and_timeout() {
        assert_eq!(
            check(&CommandConfig::default()).unwrap_err().code,
            "not_configured"
        );
        assert_eq!(
            check(&CommandConfig {
                program: "/nonexistent/argos".into(),
                ..Default::default()
            })
            .unwrap_err()
            .code,
            "not_installed"
        );
        assert_eq!(
            check(&CommandConfig {
                program: "argos".into(),
                ..Default::default()
            })
            .unwrap_err()
            .code,
            "not_absolute"
        );
        if Path::new("/bin/sleep").is_file() {
            let e = Local {
                cfg: CommandConfig {
                    program: "/bin/sleep".into(),
                    args: vec!["5".into()],
                    timeout_s: 1,
                },
            };
            let t0 = Instant::now();
            let err = e
                .translate(&Request {
                    src: "en",
                    tgt: "de",
                    texts: &["x".to_string()],
                })
                .unwrap_err();
            assert_eq!(err.code, "timeout");
            assert!(t0.elapsed() < Duration::from_secs(4));
        }
    }
}
