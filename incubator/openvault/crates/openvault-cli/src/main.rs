use anyhow::{bail, Context};
use clap::{Parser, Subcommand};
use openvault_core::crypto::KdfParams;
use openvault_core::service::{self, Host, MemoryClipboard, NoClipboard};
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;
use zeroize::Zeroizing;

/// Local encrypted password vault (unreviewed prototype: do not store real passwords yet)
#[derive(Parser)]
#[command(name = "openvault", version)]
struct Cli {
    /// Vault file (default: vault.ovault in the OpenVault data folder)
    #[arg(long, env = "OPENVAULT_VAULT", global = true)]
    vault: Option<PathBuf>,
    /// Read the master password (and, where needed, a second password) as lines from standard input
    #[arg(long, global = true)]
    password_stdin: bool,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Show whether the vault exists and its key derivation parameters (no password needed)
    Status,
    /// Create a new vault
    Init {
        /// Argon2id memory in MiB (default 64)
        #[arg(long)]
        kdf_memory: Option<u32>,
        /// Argon2id passes (default 3)
        #[arg(long)]
        kdf_passes: Option<u32>,
        /// Accept memory below 64 MiB or a single pass
        #[arg(long)]
        allow_weak_kdf: bool,
    },
    /// List items (no secrets)
    List {
        #[arg(long)]
        json: bool,
    },
    /// Show the details of one item (no secrets)
    Show { id: String },
    /// Print one secret field of an item: password, username, notes, totp
    Get {
        id: String,
        #[arg(long, default_value = "password")]
        field: String,
    },
    /// Add a login; the item password is generated unless a second stdin line is given
    Add {
        title: String,
        #[arg(long, default_value = "")]
        username: String,
        #[arg(long)]
        url: Vec<String>,
        #[arg(long, default_value = "")]
        folder: String,
        #[arg(long = "tag")]
        tags: Vec<String>,
        /// otpauth:// URI or base32 secret
        #[arg(long)]
        totp: Option<String>,
        #[arg(long, default_value_t = 20)]
        length: usize,
    },
    /// Current TOTP code of an item
    Totp { id: String },
    /// Generate a password or passphrase (no vault needed)
    Generate {
        #[arg(long, default_value_t = 20)]
        length: usize,
        /// Generate a passphrase with this many words instead
        #[arg(long)]
        words: Option<usize>,
        #[arg(long)]
        no_symbols: bool,
    },
    /// Weak, reused and old passwords (computed locally)
    Report {
        #[arg(long)]
        json: bool,
    },
    /// Check a CSV file, and import it with --commit
    Import {
        file: PathBuf,
        #[arg(long, default_value = "auto")]
        format: String,
        #[arg(long)]
        commit: bool,
    },
    /// Write an encrypted copy of the vault (same format and password) to a new file
    Backup { file: PathBuf },
    /// Write all items including passwords as PLAINTEXT CSV to a new file
    ExportCsv {
        file: PathBuf,
        #[arg(long)]
        i_understand_plaintext: bool,
    },
    /// Change the master password (first stdin line: current, second: new)
    Passwd,
    /// Measure key derivation and vault open/save times with synthetic data in a temporary folder
    Bench {
        #[arg(long, default_value_t = 10_000)]
        items: usize,
        /// Folder for the temporary vault (default: system temp folder)
        #[arg(long)]
        dir: Option<PathBuf>,
    },
    #[command(hide = true)]
    Ipc {
        cmd: String,
        #[arg(default_value = "{}")]
        args: String,
    },
    #[command(hide = true)]
    IpcServe,
}

fn default_vault() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("XDG_DATA_HOME"))
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .unwrap_or_else(|| PathBuf::from("."));
    service::default_path(&base.join("org.openecosystem.openvault"))
}

struct Secrets {
    stdin: bool,
    lines: Option<std::collections::VecDeque<Zeroizing<String>>>,
}

impl Secrets {
    fn take(&mut self) -> anyhow::Result<Option<Zeroizing<String>>> {
        if self.lines.is_none() {
            let mut all = Zeroizing::new(String::new());
            std::io::Read::read_to_string(&mut std::io::stdin(), &mut all)?;
            self.lines = Some(
                all.lines()
                    .map(|l| Zeroizing::new(l.trim_end_matches('\r').to_string()))
                    .collect(),
            );
        }
        Ok(self.lines.as_mut().and_then(|l| l.pop_front()))
    }
    fn next(&mut self, prompt: &str) -> anyhow::Result<Zeroizing<String>> {
        if self.stdin {
            self.take()?.context("not enough lines on standard input")
        } else {
            Ok(Zeroizing::new(rpassword::prompt_password(prompt).context(
                "reading the password (use --password-stdin when not on a terminal)",
            )?))
        }
    }
    fn optional(&mut self) -> anyhow::Result<Option<Zeroizing<String>>> {
        if !self.stdin {
            return Ok(None);
        }
        self.take()
    }
}

fn call(h: &Host, cmd: &str, args: Value) -> anyhow::Result<Value> {
    h.run(cmd, &args)
        .map_err(|e| anyhow::anyhow!("{} ({})", e.message, e.code))
}

fn unlock(h: &Host, s: &mut Secrets) -> anyhow::Result<Zeroizing<String>> {
    let pw = s.next("Master password: ")?;
    call(h, "unlock", json!({ "password": pw.as_str() }))?;
    Ok(pw)
}

fn date(ms: i64) -> String {
    openvault_core::iso(ms)[..10].to_string()
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let path = cli.vault.clone().unwrap_or_else(default_vault);
    let mut sec = Secrets {
        stdin: cli.password_stdin,
        lines: None,
    };
    match cli.cmd {
        Cmd::IpcServe => return serve(path),
        Cmd::Ipc { cmd, args } => {
            let h = Host::system(path, Arc::new(NoClipboard));
            let args: Value = serde_json::from_str(&args).context("ipc arguments must be JSON")?;
            let out = match h.dispatch(&cmd, &args) {
                Ok(v) => json!({ "ok": v }),
                Err(e) => json!({ "err": e }),
            };
            println!("{out}");
        }
        Cmd::Status => {
            let h = Host::system(path, Arc::new(NoClipboard));
            println!(
                "{}",
                serde_json::to_string_pretty(&call(&h, "status", json!({}))?)?
            );
        }
        Cmd::Init {
            kdf_memory,
            kdf_passes,
            allow_weak_kdf,
        } => {
            let h = Host::system(path.clone(), Arc::new(NoClipboard));
            let d = KdfParams::default();
            let kdf = KdfParams {
                m_kib: kdf_memory.map(|m| m * 1024).unwrap_or(d.m_kib),
                t: kdf_passes.unwrap_or(d.t),
                p: d.p,
            };
            let pw = sec.next("New master password: ")?;
            if !cli.password_stdin {
                let again = sec.next("Repeat: ")?;
                if again != pw {
                    bail!("the passwords differ");
                }
            }
            let r = call(
                &h,
                "create",
                json!({ "password": pw.as_str(), "kdf": kdf, "allow_weak": allow_weak_kdf }),
            )?;
            println!(
                "created {} (Argon2id {} MiB, {} passes, {} lane; key derivation {} ms)",
                path.display(),
                kdf.m_kib / 1024,
                kdf.t,
                kdf.p,
                r["kdf_ms"]
            );
        }
        Cmd::Generate {
            length,
            words,
            no_symbols,
        } => {
            let h = Host::system(path, Arc::new(NoClipboard));
            let o = match words {
                Some(w) => json!({ "mode": "words", "words": w }),
                None => json!({ "length": length, "symbols": !no_symbols }),
            };
            let g = call(&h, "generate", json!({ "options": o }))?;
            println!("{}", g["password"].as_str().unwrap_or(""));
            eprintln!(
                "about {:.0} bits of entropy",
                g["entropy_bits"].as_f64().unwrap_or(0.0)
            );
        }
        Cmd::Bench { items, dir } => bench(items, dir)?,
        cmd => {
            let h = Host::system(path, Arc::new(NoClipboard));
            let master = unlock(&h, &mut sec)?;
            run_unlocked(&h, cmd, &mut sec, &master)?;
        }
    }
    Ok(())
}

fn run_unlocked(h: &Host, cmd: Cmd, sec: &mut Secrets, master: &str) -> anyhow::Result<()> {
    match cmd {
        Cmd::List { json } => {
            let v = call(h, "list", json!({}))?;
            if json {
                println!("{}", serde_json::to_string_pretty(&v["items"])?);
            } else {
                println!(
                    "{:<24} {:<5} {:<32} {:<28} {:<16} CHANGED",
                    "ID", "KIND", "TITLE", "USERNAME", "FOLDER"
                );
                for i in v["items"].as_array().into_iter().flatten() {
                    println!(
                        "{:<24} {:<5} {:<32} {:<28} {:<16} {}",
                        i["id"].as_str().unwrap_or(""),
                        i["kind"].as_str().unwrap_or(""),
                        i["title"]
                            .as_str()
                            .unwrap_or("")
                            .chars()
                            .take(32)
                            .collect::<String>(),
                        i["username"]
                            .as_str()
                            .unwrap_or("")
                            .chars()
                            .take(28)
                            .collect::<String>(),
                        i["folder"].as_str().unwrap_or(""),
                        date(i["updated"].as_i64().unwrap_or(0))
                    );
                }
            }
        }
        Cmd::Show { id } => println!(
            "{}",
            serde_json::to_string_pretty(&call(h, "get", json!({ "id": id }))?)?
        ),
        Cmd::Get { id, field } => {
            let v = call(h, "reveal", json!({ "id": id, "field": field }))?;
            println!("{}", v["value"].as_str().unwrap_or(""));
        }
        Cmd::Totp { id } => {
            let v = call(h, "reveal", json!({ "id": id, "field": "totp_code" }))?;
            println!("{}", v["code"].as_str().unwrap_or(""));
            eprintln!("valid for {} s", v["remaining"]);
        }
        Cmd::Add {
            title,
            username,
            url,
            folder,
            tags,
            totp,
            length,
        } => {
            let pw = match sec.optional()? {
                Some(p) => p,
                None => Zeroizing::new(
                    call(h, "generate", json!({ "options": { "length": length } }))?["password"]
                        .as_str()
                        .unwrap_or("")
                        .to_string(),
                ),
            };
            let r = call(
                h,
                "add",
                json!({ "item": { "title": title, "username": username, "password": pw.as_str(), "urls": url, "folder": folder, "tags": tags, "totp": totp } }),
            )?;
            println!("{}", r["id"].as_str().unwrap_or(""));
        }
        Cmd::Report { json } => {
            let r = call(h, "report", json!({}))?;
            if json {
                println!("{}", serde_json::to_string_pretty(&r)?);
            } else {
                println!(
                    "logins: {}, with password: {}, with TOTP: {}",
                    r["logins"], r["with_password"], r["with_totp"]
                );
                println!("weak: {}", r["weak"].as_array().map_or(0, Vec::len));
                for e in r["weak"].as_array().into_iter().flatten() {
                    println!(
                        "  {} ({}), score {}",
                        e["title"].as_str().unwrap_or(""),
                        e["username"].as_str().unwrap_or(""),
                        e["score"]
                    );
                }
                println!(
                    "reused: {} groups",
                    r["reused"].as_array().map_or(0, Vec::len)
                );
                for g in r["reused"].as_array().into_iter().flatten() {
                    let t: Vec<&str> = g
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|e| e["title"].as_str())
                        .collect();
                    println!("  {}", t.join(", "));
                }
                println!(
                    "older than one year: {}",
                    r["old"].as_array().map_or(0, Vec::len)
                );
                println!(
                    "http:// addresses: {}",
                    r["insecure_url"].as_array().map_or(0, Vec::len)
                );
            }
        }
        Cmd::Import {
            file,
            format,
            commit,
        } => {
            let file = std::path::absolute(&file)?;
            let v = call(
                h,
                if commit {
                    "import_commit"
                } else {
                    "import_preview"
                },
                json!({ "path": file, "format": format }),
            )?;
            println!(
                "format {}, {} items ({} logins, {} notes), {} duplicates skipped, {} problems",
                v["format"].as_str().unwrap_or(""),
                v["items"],
                v["logins"],
                v["notes"],
                v["duplicates"],
                v["problems"].as_array().map_or(0, Vec::len)
            );
            for p in v["problems"].as_array().into_iter().flatten() {
                println!(
                    "  row {}: {}{}",
                    p["row"],
                    p["code"].as_str().unwrap_or(""),
                    p["field"]
                        .as_str()
                        .map(|f| format!(" ({f})"))
                        .unwrap_or_default()
                );
            }
            if commit {
                println!(
                    "imported {}. Delete the plaintext CSV file when you no longer need it.",
                    v["imported"]
                );
            } else {
                println!("nothing written; add --commit to import");
            }
        }
        Cmd::Backup { file } => {
            let file = std::path::absolute(&file)?;
            let v = call(h, "backup", json!({ "path": file }))?;
            println!(
                "encrypted backup written: {} ({} items, {} bytes)",
                v["path"].as_str().unwrap_or(""),
                v["items"],
                v["bytes"]
            );
        }
        Cmd::ExportCsv {
            file,
            i_understand_plaintext,
        } => {
            if !i_understand_plaintext {
                bail!("the CSV file will contain every password in plain text; add --i-understand-plaintext to continue");
            }
            let file = std::path::absolute(&file)?;
            let v = call(
                h,
                "export_csv",
                json!({ "path": file, "confirm_plaintext": true }),
            )?;
            println!(
                "PLAINTEXT export written: {} ({} items). Delete it when done.",
                v["path"].as_str().unwrap_or(""),
                v["items"]
            );
        }
        Cmd::Passwd => {
            let new = sec.next("New master password: ")?;
            if !sec.stdin {
                let again = sec.next("Repeat: ")?;
                if again != new {
                    bail!("the passwords differ");
                }
            }
            call(
                h,
                "change_password",
                json!({ "current": master, "new": new.as_str() }),
            )?;
            println!("master password changed");
        }
        _ => unreachable!(),
    }
    Ok(())
}

fn serve(path: PathBuf) -> anyhow::Result<()> {
    let test = std::env::var("OPENVAULT_TEST_MODE").as_deref() == Ok("1");
    let mut h = Host::system(path, Arc::new(MemoryClipboard::default()));
    if test {
        h = h.with_test_mode();
        if let Some(ms) = std::env::var("OPENVAULT_TEST_IDLE_MS")
            .ok()
            .and_then(|v| v.parse().ok())
        {
            h.set_idle_override_ms(Some(ms));
        }
    }
    let ticker = h.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(std::time::Duration::from_millis(500));
        ticker.tick();
    });
    let stdin = std::io::stdin();
    let mut out = std::io::stdout();
    for line in stdin.lock().lines() {
        let line = Zeroizing::new(line?);
        if line.trim().is_empty() {
            continue;
        }
        let req: Value = match serde_json::from_str(&line) {
            Ok(v) => v,
            Err(_) => {
                writeln!(out, "{}", json!({ "id": null, "err": "bad request" }))?;
                continue;
            }
        };
        let cmd = req["cmd"].as_str().unwrap_or("");
        let res = match h.dispatch(cmd, &req["args"]) {
            Ok(v) => json!({ "id": req["id"], "ok": v }),
            Err(e) => json!({ "id": req["id"], "err": e }),
        };
        writeln!(out, "{res}")?;
        out.flush()?;
    }
    Ok(())
}

fn bench(items: usize, dir: Option<PathBuf>) -> anyhow::Result<()> {
    let tmp = dir
        .unwrap_or_else(std::env::temp_dir)
        .join(format!("openvault-bench-{}", openvault_core::random_id()));
    std::fs::create_dir_all(&tmp)?;
    let path = tmp.join("bench.ovault");
    let res = (|| -> anyhow::Result<()> {
        let pw = "synthetic-benchmark-password";
        let h = Host::system(path.clone(), Arc::new(NoClipboard));
        let d = KdfParams::default();
        let r = call(&h, "create", json!({ "password": pw }))?;
        println!(
            "kdf argon2id m={} KiB t={} p={}: create empty vault {} ms",
            d.m_kib, d.t, d.p, r["kdf_ms"]
        );
        let salt = [7u8; 32];
        for run in 1..=3 {
            let t0 = Instant::now();
            openvault_core::crypto::derive(pw.as_bytes(), &salt, &d)?;
            println!(
                "key derivation only, run {run}: {} ms",
                t0.elapsed().as_millis()
            );
        }
        let csv = tmp.join("items.csv");
        let mut s = String::from("title,username,password,url,notes,folder,tags\n");
        for i in 0..items {
            s.push_str(&format!("Synthetic {i},user{i}@example.test,Synth-{i}-pw-{:08x},https://site{i}.example.test/login,note {i},Folder {},tag{}\n", i * 2654435761usize % 0xffffffff, i % 20, i % 7));
        }
        std::fs::write(&csv, s)?;
        let t0 = Instant::now();
        let v = call(
            &h,
            "import_commit",
            json!({ "path": csv, "skip_duplicates": false }),
        )?;
        println!(
            "import {} items (CSV parse, strength scoring, encrypt, atomic save): {} ms",
            v["imported"],
            t0.elapsed().as_millis()
        );
        std::fs::remove_file(&csv)?;
        let size = std::fs::metadata(&path)?.len();
        println!("vault file: {size} bytes");
        call(&h, "lock", json!({}))?;
        for run in 1..=3 {
            let t0 = Instant::now();
            let r = call(&h, "unlock", json!({ "password": pw }))?;
            let total = t0.elapsed().as_millis();
            println!(
                "unlock run {run}: total {total} ms (read file excluded; key derivation + decrypt + parse {} ms)",
                r["open_ms"]
            );
            let id = call(&h, "list", json!({}))?["items"][0]["id"]
                .as_str()
                .unwrap_or("")
                .to_string();
            let t0 = Instant::now();
            call(
                &h,
                "set_favourite",
                json!({ "id": id, "favourite": run % 2 == 1 }),
            )?;
            println!("save run {run} ({items} items, change check + encrypt + verify + backup + atomic replace): {} ms", t0.elapsed().as_millis());
            let t0 = Instant::now();
            let l = call(&h, "list", json!({}))?;
            println!(
                "list run {run}: {} items in {} ms",
                l["items"].as_array().map_or(0, Vec::len),
                t0.elapsed().as_millis()
            );
            call(&h, "lock", json!({}))?;
        }
        Ok(())
    })();
    let _ = std::fs::remove_dir_all(&tmp);
    res
}
