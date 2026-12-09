use anyhow::{bail, Context, Result};
use chrono::Utc;
use clap::{Parser, Subcommand};
use openhub_core::catalog::{decode_public, decode_secret, encode_public, encode_secret, generate_key};
use openhub_core::digest::sha256_hex;
use openhub_core::{Catalog, Channel, Config, Hub, Outcome, SignedCatalog, TrustedKey, VerifyPolicy};
use std::io::{BufRead, IsTerminal, Write};
use std::path::{Path, PathBuf};

#[derive(Parser)]
#[command(name = "openhub", version, about = "Install, update and remove Open ecosystem applications from a signed catalogue")]
struct Cli {
    #[arg(long, env = "OPENHUB_HOME", default_value = "openhub-data", global = true)]
    root: PathBuf,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    #[command(about = "Create a data folder that trusts the given keys and sources")]
    Init {
        #[arg(long, required = true)]
        source: Vec<String>,
        #[arg(long = "trust", required = true)]
        trust: Vec<PathBuf>,
        #[arg(long, default_value = "stable")]
        channel: String,
        #[arg(long, default_value_t = 1)]
        threshold: usize,
    },
    #[command(about = "Create a new Ed25519 signing key pair")]
    Keygen {
        #[arg(long)]
        secret: PathBuf,
        #[arg(long)]
        public: PathBuf,
    },
    #[command(about = "Sign a catalogue JSON file")]
    Sign {
        #[arg(long)]
        key: PathBuf,
        catalog: PathBuf,
        #[arg(long)]
        out: PathBuf,
    },
    #[command(about = "Check a signed catalogue against trusted keys")]
    Verify {
        signed: PathBuf,
        #[arg(long = "trust", required = true)]
        trust: Vec<PathBuf>,
    },
    #[command(about = "Print the size and SHA-256 of a file")]
    Hash {
        file: PathBuf,
    },
    #[command(about = "Download and verify the catalogue")]
    Refresh,
    #[command(about = "List applications in the catalogue")]
    List {
        #[arg(long)]
        json: bool,
    },
    #[command(about = "Show details of one application")]
    Info {
        id: String,
    },
    #[command(about = "Download, verify and install an application")]
    Install {
        id: String,
        #[arg(long)]
        version: Option<String>,
        #[arg(long, short)]
        yes: bool,
    },
    #[command(about = "List installed applications with a newer release")]
    Updates {
        #[arg(long)]
        json: bool,
    },
    #[command(about = "Update one or all installed applications")]
    Update {
        id: Option<String>,
        #[arg(long)]
        all: bool,
        #[arg(long, short)]
        yes: bool,
    },
    #[command(about = "Switch back to the previously installed version")]
    Rollback {
        id: String,
        #[arg(long, short)]
        yes: bool,
    },
    #[command(about = "Remove an installed application")]
    Uninstall {
        id: String,
        #[arg(long, short)]
        yes: bool,
    },
    #[command(about = "Show the action log")]
    History {
        #[arg(long)]
        json: bool,
    },
    #[command(about = "Start an installed application")]
    Launch {
        id: String,
    },
    #[command(about = "Show or set the release channel")]
    Channel {
        channel: Option<String>,
    },
    #[command(about = "Print the full state as JSON")]
    Overview,
}

fn main() {
    if let Err(e) = run(Cli::parse()) {
        eprintln!("error: {e:#}");
        std::process::exit(1);
    }
}

fn read_trusted(p: &Path) -> Result<TrustedKey> {
    let t: TrustedKey = serde_json::from_slice(&std::fs::read(p).with_context(|| format!("reading {}", p.display()))?)
        .with_context(|| format!("{} is not a public key file", p.display()))?;
    decode_public(&t)?;
    Ok(t)
}

fn confirm(question: &str, yes: bool) -> Result<()> {
    if yes {
        return Ok(());
    }
    if !std::io::stdin().is_terminal() {
        bail!("{question} needs confirmation: rerun with --yes");
    }
    print!("{question} [y/N] ");
    std::io::stdout().flush()?;
    let mut line = String::new();
    std::io::stdin().lock().read_line(&mut line)?;
    if !matches!(line.trim(), "y" | "Y" | "yes" | "j" | "J" | "ja") {
        bail!("cancelled");
    }
    Ok(())
}

fn catalog(hub: &mut Hub) -> Result<(Catalog, openhub_core::Source)> {
    match hub.catalog(Utc::now()) {
        Ok(c) => Ok(c),
        Err(openhub_core::Error::NotFound(_)) | Err(openhub_core::Error::Expired(_)) => {
            hub.refresh(Utc::now())?;
            Ok(hub.catalog(Utc::now())?)
        }
        Err(e) => Err(e.into()),
    }
}

fn progress_bar() -> impl FnMut(u64, u64) {
    let mut last = 0;
    let tty = std::io::stderr().is_terminal();
    move |done, total| {
        let pct = (done * 100).checked_div(total).unwrap_or(100);
        if tty && pct != last {
            last = pct;
            eprint!("\r  {pct:>3} %  {:.1} / {:.1} MB", done as f64 / 1e6, total as f64 / 1e6);
            if done == total {
                eprintln!();
            }
        }
    }
}

fn install(hub: &mut Hub, id: &str, version: Option<&str>, yes: bool) -> Result<()> {
    let (cat, src) = catalog(hub)?;
    let v = version.map(semver::Version::parse).transpose().context("version is not semver")?;
    let plan = hub.plan(&cat, id, v.as_ref())?;
    let what = match (&plan.from, plan.action) {
        (Some(f), a) => format!("{:?} {} {f} -> {}", a, plan.app.name, plan.release.version),
        (None, a) => format!("{:?} {} {}", a, plan.app.name, plan.release.version),
    };
    println!("{what} ({:.1} MB, {}, sha256 {})", plan.artifact.size as f64 / 1e6, plan.artifact.platform, &plan.artifact.sha256[..16]);
    if !plan.release.notes.is_empty() {
        println!("  {}", plan.release.notes);
    }
    confirm("Proceed?", yes)?;
    match hub.execute(&plan, &src, progress_bar())? {
        Outcome::Installed { path } => println!("installed and verified: {}", path.display()),
        Outcome::InstallerReady { path } => println!(
            "verified installer saved to {}\nOpenHub does not run installers by itself; start it yourself if you want to continue.",
            path.display()
        ),
    }
    Ok(())
}

fn run(cli: Cli) -> Result<()> {
    match cli.cmd {
        Cmd::Keygen { secret, public } => {
            if secret.exists() {
                bail!("{} exists, refusing to overwrite a key", secret.display());
            }
            let key = generate_key();
            write_private(&secret, encode_secret(&key).as_bytes())?;
            let pubk = encode_public(&key.verifying_key());
            std::fs::write(&public, serde_json::to_vec_pretty(&pubk)?)?;
            println!("key id {}\nsecret key: {} (keep offline)\npublic key: {}", pubk.key_id, secret.display(), public.display());
        }
        Cmd::Sign { key, catalog, out } => {
            let k = decode_secret(&std::fs::read_to_string(&key)?)?;
            let cat: Catalog = serde_json::from_slice(&std::fs::read(&catalog)?).context("catalogue JSON")?;
            let signed = cat.sign(&[&k])?;
            std::fs::write(&out, serde_json::to_vec_pretty(&signed)?)?;
            println!("signed {} apps, sequence {}, expires {}", cat.apps.len(), cat.sequence, cat.expires);
        }
        Cmd::Verify { signed, trust } => {
            let trusted = trust.iter().map(|p| read_trusted(p)).collect::<Result<Vec<_>>>()?;
            let s: SignedCatalog = serde_json::from_slice(&std::fs::read(&signed)?)?;
            let cat = s.verify(&VerifyPolicy { trusted: &trusted, threshold: 1, now: Utc::now(), min_sequence: 0 })?;
            println!("valid: sequence {}, {} apps, expires {}", cat.sequence, cat.apps.len(), cat.expires);
        }
        Cmd::Hash { file } => {
            let data = std::fs::read(&file)?;
            println!("{}  {} bytes  {}", sha256_hex(&data), data.len(), file.display());
        }
        Cmd::Init { source, trust, channel, threshold } => {
            let trusted_keys = trust.iter().map(|p| read_trusted(p)).collect::<Result<Vec<_>>>()?;
            let channel: Channel = channel.parse()?;
            let hub = Hub::init(
                &cli.root,
                Config { sources: source, trusted_keys, threshold, channel, platform: openhub_core::current_platform() },
            )?;
            println!("initialised {} for {}", hub.root().display(), hub.config.platform);
        }
        cmd => {
            let mut hub = Hub::open(&cli.root)?;
            match cmd {
                Cmd::Refresh => {
                    let cat = hub.refresh(Utc::now())?;
                    println!("catalogue verified: sequence {}, {} apps, expires {}", cat.sequence, cat.apps.len(), cat.expires);
                }
                Cmd::List { json } => {
                    let (cat, _) = catalog(&mut hub)?;
                    let rows: Vec<_> = cat
                        .apps
                        .iter()
                        .map(|a| {
                            let latest = a.latest(hub.config.channel, &hub.config.platform).map(|r| r.version.to_string());
                            let inst = hub.state.installed.get(&a.id).map(|i| i.version.to_string());
                            serde_json::json!({"id": a.id, "name": a.name, "category": a.category, "latest": latest, "installed": inst})
                        })
                        .collect();
                    if json {
                        println!("{}", serde_json::to_string_pretty(&rows)?);
                    } else {
                        println!("{:<16} {:<22} {:<14} {:<10} INSTALLED", "ID", "NAME", "CATEGORY", "LATEST");
                        for r in rows {
                            let s = |k: &str| r[k].as_str().unwrap_or("-").to_string();
                            println!("{:<16} {:<22} {:<14} {:<10} {}", s("id"), s("name"), s("category"), s("latest"), s("installed"));
                        }
                    }
                }
                Cmd::Info { id } => {
                    let (cat, _) = catalog(&mut hub)?;
                    let app = cat.app(&id).with_context(|| format!("{id} is not in the catalogue"))?;
                    println!("{} ({})\n{}\ncategory {}  licence {}  {}", app.name, app.id, app.summary, app.category, app.license, app.homepage);
                    let mut rel: Vec<_> = app.releases.iter().collect();
                    rel.sort_by(|a, b| b.version.cmp(&a.version));
                    for r in rel {
                        let plats: Vec<_> = r.artifacts.iter().map(|a| a.platform.as_str()).collect();
                        println!("  {:<10} {:<13} {}  [{}]  {}", r.version, format!("{:?}", r.channel).to_lowercase(), r.published.date_naive(), plats.join(", "), r.notes);
                    }
                }
                Cmd::Install { id, version, yes } => install(&mut hub, &id, version.as_deref(), yes)?,
                Cmd::Updates { json } => {
                    let (cat, _) = catalog(&mut hub)?;
                    let ups = hub.updates(&cat);
                    if json {
                        println!("{}", serde_json::to_string_pretty(&ups)?);
                    } else if ups.is_empty() {
                        println!("all installed applications are up to date");
                    } else {
                        for u in ups {
                            println!("{:<16} {} -> {}", u.id, u.installed, u.available);
                        }
                    }
                }
                Cmd::Update { id, all, yes } => {
                    let (cat, _) = catalog(&mut hub)?;
                    let ids: Vec<String> = match (id, all) {
                        (Some(i), false) => vec![i],
                        (None, true) => hub.updates(&cat).into_iter().map(|u| u.id).collect(),
                        _ => bail!("give an app id or --all"),
                    };
                    if ids.is_empty() {
                        println!("nothing to update");
                    }
                    for i in ids {
                        install(&mut hub, &i, None, yes)?;
                    }
                }
                Cmd::Rollback { id, yes } => {
                    confirm(&format!("Switch {id} back to the previous version?"), yes)?;
                    let v = hub.rollback(&id)?;
                    println!("{id} now runs {v}");
                }
                Cmd::Uninstall { id, yes } => {
                    confirm(&format!("Remove {id} and all kept versions from {}?", hub.root().display()), yes)?;
                    hub.uninstall(&id)?;
                    println!("{id} removed");
                }
                Cmd::History { json } => {
                    let h = hub.history()?;
                    if json {
                        println!("{}", serde_json::to_string_pretty(&h)?);
                    } else {
                        for e in h {
                            let v = e.version.map(|v| v.to_string()).unwrap_or_default();
                            let f = e.from.map(|v| format!(" (from {v})")).unwrap_or_default();
                            println!("{}  {:<10} {:<14} {:<8}{}  {}{}", e.at.format("%Y-%m-%d %H:%M"), e.action, e.app, v, f, if e.ok { "ok" } else { "FAILED " }, e.detail);
                        }
                    }
                }
                Cmd::Launch { id } => {
                    let p = hub.entry_path(&id)?;
                    std::process::Command::new(&p).current_dir(p.parent().unwrap_or(Path::new("."))).spawn()?;
                    println!("started {}", p.display());
                }
                Cmd::Channel { channel } => {
                    if let Some(c) = channel {
                        hub.config.channel = c.parse()?;
                        std::fs::write(hub.root().join("config.json"), serde_json::to_vec_pretty(&hub.config)?)?;
                    }
                    println!("{}", format!("{:?}", hub.config.channel).to_lowercase());
                }
                Cmd::Overview => {
                    println!("{}", serde_json::to_string_pretty(&openhub_core::view::overview(&hub, Utc::now()))?);
                }
                _ => unreachable!(),
            }
        }
    }
    Ok(())
}

fn write_private(p: &Path, data: &[u8]) -> Result<()> {
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    opts.open(p)?.write_all(data)?;
    Ok(())
}
