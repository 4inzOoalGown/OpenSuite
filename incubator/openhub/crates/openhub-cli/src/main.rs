use anyhow::{bail, Context, Result};
use chrono::Utc;
use clap::{Parser, Subcommand};
use openhub_core::catalog::{
    decode_public, decode_secret, encode_public, encode_secret, generate_key,
};
use openhub_core::digest::sha256_hex;
use openhub_core::service::{self, Settings};
use openhub_core::{
    Catalog, Channel, Config, Hub, Outcome, SignedCatalog, TrustedKey, Verified, VerifyPolicy,
};
use std::io::{BufRead, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

#[derive(Parser)]
#[command(
    name = "openhub",
    version,
    about = "Install, update and remove Open ecosystem applications from a signed catalogue"
)]
struct Cli {
    #[arg(
        long,
        env = "OPENHUB_HOME",
        default_value = "openhub-data",
        global = true
    )]
    root: PathBuf,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    #[command(
        about = "Create a data folder that trusts the given keys (signed catalogue) or root file (TUF repository)"
    )]
    Init {
        #[arg(long, required = true)]
        source: Vec<String>,
        #[arg(long = "trust", required_unless_present = "root_file")]
        trust: Vec<PathBuf>,
        #[arg(
            long,
            help = "Trusted TUF root.json; the sources are then TUF repositories"
        )]
        root_file: Option<PathBuf>,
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
    Hash { file: PathBuf },
    #[command(about = "Download and verify the catalogue")]
    Refresh,
    #[command(about = "List applications in the catalogue")]
    List {
        #[arg(long)]
        json: bool,
    },
    #[command(about = "Show details of one application")]
    Info { id: String },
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
    Launch { id: String },
    #[command(about = "Show or set the release channel")]
    Channel { channel: Option<String> },
    #[command(about = "Print the full state as JSON")]
    Overview,
    #[command(about = "List, add or remove trusted signing keys and set the threshold")]
    Trust {
        #[command(subcommand)]
        action: Option<TrustCmd>,
    },
    #[command(about = "Show or change settings")]
    Config {
        #[arg(long)]
        keep_installers: Option<usize>,
        #[arg(
            long,
            help = "system, off, or a proxy address such as http://proxy:3128"
        )]
        proxy: Option<String>,
        #[arg(
            long,
            help = "mozilla (bundled roots) or system (the operating system's store)"
        )]
        roots: Option<String>,
        #[arg(long, help = "Trust only the CA certificates in this PEM file")]
        ca_file: Option<PathBuf>,
        #[arg(long, conflicts_with = "ca_file", help = "Stop using a CA file")]
        no_ca_file: bool,
        #[arg(long, help = "Create Start menu entries on Windows (true or false)")]
        start_menu: Option<bool>,
    },
    #[command(hide = true)]
    Dev {
        #[command(subcommand)]
        cmd: DevCmd,
    },
    #[command(hide = true)]
    Ipc {
        cmd: String,
        #[arg(default_value = "{}")]
        args: String,
    },
}

#[derive(Subcommand)]
enum TrustCmd {
    #[command(about = "Trust another public key file")]
    Add { file: PathBuf },
    #[command(about = "Stop trusting a key by its id")]
    Remove {
        key_id: String,
        #[arg(long, short)]
        yes: bool,
    },
    #[command(about = "Signatures from distinct trusted keys required per catalogue")]
    Threshold { n: usize },
    #[command(
        about = "Take update metadata from a TUF repository: switch from the signed catalogue, or trust a root file explicitly"
    )]
    Tuf {
        #[arg(
            long,
            help = "Repository folder or https:// address (holds metadata/ and targets/)"
        )]
        source: Option<String>,
        #[arg(
            long,
            help = "Trust this root.json explicitly instead of accepting 1.root.json signed by the current catalogue keys"
        )]
        root_file: Option<PathBuf>,
        #[arg(long, short)]
        yes: bool,
    },
}

#[derive(Subcommand)]
enum DevCmd {
    #[command(about = "Create a TUF test repository with freshly generated test keys")]
    #[command(name = "tuf-init")]
    Init {
        dir: PathBuf,
        #[arg(long, help = "Without consistent snapshots")]
        plain: bool,
        #[arg(
            long = "root-key",
            help = "Secret key file from openhub keygen used as a root key"
        )]
        root_key: Vec<PathBuf>,
        #[arg(long)]
        root_threshold: Option<u64>,
    },
    #[command(about = "Add targets and publish new targets, snapshot and timestamp metadata")]
    #[command(name = "tuf-publish")]
    Publish {
        dir: PathBuf,
        #[arg(long, help = "Catalogue document (schema 2) published as catalog.json")]
        catalog: Option<PathBuf>,
        #[arg(long = "target")]
        target: Vec<PathBuf>,
    },
    #[command(
        about = "Replace the keys of a role with new test keys in a new root version, then publish"
    )]
    #[command(name = "tuf-rotate")]
    Rotate {
        dir: PathBuf,
        #[arg(long)]
        role: String,
        #[arg(long, default_value_t = 1)]
        keys: usize,
        #[arg(long, default_value_t = 1)]
        threshold: u64,
    },
    #[command(about = "Sign a new timestamp")]
    #[command(name = "tuf-timestamp")]
    Timestamp { dir: PathBuf },
}

fn main() {
    if let Err(e) = run(Cli::parse()) {
        eprintln!("error: {e:#}");
        std::process::exit(1);
    }
}

fn read_trusted(p: &Path) -> Result<TrustedKey> {
    let t: TrustedKey = serde_json::from_slice(
        &std::fs::read(p).with_context(|| format!("reading {}", p.display()))?,
    )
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

fn catalog(hub: &mut Hub) -> Result<Verified> {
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
            eprint!(
                "\r  {pct:>3} %  {:.1} / {:.1} MB",
                done as f64 / 1e6,
                total as f64 / 1e6
            );
            if done == total {
                eprintln!();
            }
        }
    }
}

fn install(hub: &mut Hub, id: &str, version: Option<&str>, yes: bool) -> Result<()> {
    let verified = catalog(hub)?;
    let v = version
        .map(semver::Version::parse)
        .transpose()
        .context("version is not semver")?;
    let plan = hub.plan(&verified.catalog, id, v.as_ref())?;
    let what = match (&plan.from, plan.action) {
        (Some(f), a) => format!("{:?} {} {f} -> {}", a, plan.app.name, plan.release.version),
        (None, a) => format!("{:?} {} {}", a, plan.app.name, plan.release.version),
    };
    println!(
        "{what} ({:.1} MB, {}, sha256 {})",
        plan.artifact.size as f64 / 1e6,
        plan.artifact.platform,
        &plan.artifact.sha256[..16]
    );
    if !plan.release.notes.is_empty() {
        println!("  {}", plan.release.notes);
    }
    confirm("Proceed?", yes)?;
    let meta = match &verified.metadata {
        Some(v) => format!("update metadata verified (TUF {v})"),
        None => format!(
            "update metadata verified (signed catalogue, sequence {})",
            verified.catalog.sequence
        ),
    };
    match hub.execute(&plan, &verified, &AtomicBool::new(false), progress_bar())? {
        Outcome::Installed {
            path,
            notes,
            signature,
            publisher,
        } => {
            println!("installed: {}", path.display());
            println!("package checksum verified (size and SHA-256)\n{meta}");
            if let Some(sig) = signature {
                println!("entry program: {sig}; {publisher}");
            }
            for n in notes {
                println!("note: {n}");
            }
        }
        Outcome::InstallerReady {
            path,
            signature,
            publisher,
        } => println!(
            "verified installer saved to {}\npackage checksum verified (size and SHA-256)\n{meta}\n{signature}\n{publisher}\nOpenHub does not run installers by itself; start it yourself if you want to continue.",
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
            println!(
                "key id {}\nsecret key: {} (keep offline)\npublic key: {}",
                pubk.key_id,
                secret.display(),
                public.display()
            );
        }
        Cmd::Sign { key, catalog, out } => {
            let k = decode_secret(&std::fs::read_to_string(&key)?)?;
            let cat: Catalog =
                serde_json::from_slice(&std::fs::read(&catalog)?).context("catalogue JSON")?;
            let signed = cat.sign(&[&k])?;
            std::fs::write(&out, serde_json::to_vec_pretty(&signed)?)?;
            println!(
                "signed {} apps, sequence {}, expires {}",
                cat.apps.len(),
                cat.sequence,
                cat.expires
            );
        }
        Cmd::Verify { signed, trust } => {
            let trusted = trust
                .iter()
                .map(|p| read_trusted(p))
                .collect::<Result<Vec<_>>>()?;
            let s: SignedCatalog = serde_json::from_slice(&std::fs::read(&signed)?)?;
            let cat = s.verify(&VerifyPolicy {
                trusted: &trusted,
                threshold: 1,
                now: Utc::now(),
                min_sequence: 0,
            })?;
            println!(
                "valid: sequence {}, {} apps, expires {}",
                cat.sequence,
                cat.apps.len(),
                cat.expires
            );
        }
        Cmd::Hash { file } => {
            let data = std::fs::read(&file)?;
            println!(
                "{}  {} bytes  {}",
                sha256_hex(&data),
                data.len(),
                file.display()
            );
        }
        Cmd::Init {
            source,
            trust,
            root_file,
            channel,
            threshold,
        } => {
            let trusted_keys = trust
                .iter()
                .map(|p| read_trusted(p))
                .collect::<Result<Vec<_>>>()?;
            let channel: Channel = channel.parse()?;
            let config = Config::new(source, trusted_keys, threshold, channel);
            let hub = match root_file {
                Some(r) => {
                    let bytes =
                        std::fs::read(&r).with_context(|| format!("reading {}", r.display()))?;
                    Hub::init_tuf(&cli.root, config, &bytes)?
                }
                None => Hub::init(&cli.root, config)?,
            };
            println!(
                "initialised {} for {}",
                hub.root().display(),
                hub.config.platform
            );
        }
        Cmd::Dev { cmd } => dev(cmd)?,
        Cmd::Ipc { cmd, args } => {
            let args: serde_json::Value =
                serde_json::from_str(&args).context("ipc arguments must be JSON")?;
            static CANCEL: AtomicBool = AtomicBool::new(false);
            std::thread::spawn(|| {
                for line in std::io::stdin().lines().map_while(|l| l.ok()) {
                    if line.trim() == "cancel" {
                        CANCEL.store(true, std::sync::atomic::Ordering::Relaxed);
                    }
                }
            });
            let cancel = &CANCEL;
            let mut progress = |id: &str, done: u64, total: u64| {
                eprintln!(
                    "{}",
                    serde_json::json!({ "id": id, "done": done, "total": total })
                );
            };
            let out = match service::dispatch(&cli.root, &cmd, &args, cancel, &mut progress) {
                Ok(v) => serde_json::json!({ "ok": v }),
                Err(e) => serde_json::json!({ "err": e.to_string() }),
            };
            println!("{out}");
        }
        cmd => {
            let mut hub = Hub::open(&cli.root)?;
            match cmd {
                Cmd::Refresh => {
                    let cat = hub.refresh(Utc::now())?;
                    match (&hub.config.format, &hub.state.tuf) {
                        (openhub_core::Format::Tuf, Some(t)) => println!(
                            "update metadata verified: TUF {}, {} apps, expires {}{}",
                            t.versions(),
                            cat.apps.len(),
                            cat.expires,
                            if t.test_repository {
                                " (test repository)"
                            } else {
                                ""
                            }
                        ),
                        _ => println!(
                            "catalogue verified: sequence {}, {} apps, expires {}",
                            cat.sequence,
                            cat.apps.len(),
                            cat.expires
                        ),
                    }
                }
                Cmd::List { json } => {
                    let cat = catalog(&mut hub)?.catalog;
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
                        println!(
                            "{:<16} {:<22} {:<14} {:<10} INSTALLED",
                            "ID", "NAME", "CATEGORY", "LATEST"
                        );
                        for r in rows {
                            let s = |k: &str| r[k].as_str().unwrap_or("-").to_string();
                            println!(
                                "{:<16} {:<22} {:<14} {:<10} {}",
                                s("id"),
                                s("name"),
                                s("category"),
                                s("latest"),
                                s("installed")
                            );
                        }
                    }
                }
                Cmd::Info { id } => {
                    let cat = catalog(&mut hub)?.catalog;
                    let app = cat
                        .app(&id)
                        .with_context(|| format!("{id} is not in the catalogue"))?;
                    println!(
                        "{} ({})\n{}\ncategory {}  licence {}  {}",
                        app.name, app.id, app.summary, app.category, app.license, app.homepage
                    );
                    let mut rel: Vec<_> = app.releases.iter().collect();
                    rel.sort_by(|a, b| b.version.cmp(&a.version));
                    for r in rel {
                        let plats: Vec<_> =
                            r.artifacts.iter().map(|a| a.platform.as_str()).collect();
                        println!(
                            "  {:<10} {:<13} {}  [{}]  {}",
                            r.version,
                            format!("{:?}", r.channel).to_lowercase(),
                            r.published.date_naive(),
                            plats.join(", "),
                            r.notes
                        );
                    }
                }
                Cmd::Install { id, version, yes } => {
                    install(&mut hub, &id, version.as_deref(), yes)?
                }
                Cmd::Updates { json } => {
                    let cat = catalog(&mut hub)?.catalog;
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
                    let cat = catalog(&mut hub)?.catalog;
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
                    confirm(
                        &format!(
                            "Remove {id} and all kept versions from {}?",
                            hub.root().display()
                        ),
                        yes,
                    )?;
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
                            println!(
                                "{}  {:<10} {:<14} {:<8}{}  {}{}",
                                e.at.format("%Y-%m-%d %H:%M"),
                                e.action,
                                e.app,
                                v,
                                f,
                                if e.ok { "ok" } else { "FAILED " },
                                e.detail
                            );
                        }
                    }
                }
                Cmd::Launch { id } => {
                    let l = service::launch(&cli.root, &id)?;
                    if l.running {
                        println!("started {} (process {})", l.path.display(), l.pid);
                    } else {
                        println!("{} ran and ended with code 0", l.path.display());
                    }
                }
                Cmd::Channel { channel } => {
                    if let Some(c) = channel {
                        service::configure(
                            &cli.root,
                            Settings {
                                channel: Some(c.parse()?),
                                ..Default::default()
                            },
                        )?;
                        hub.reload()?;
                    }
                    println!("{}", format!("{:?}", hub.config.channel).to_lowercase());
                }
                Cmd::Trust {
                    action:
                        Some(TrustCmd::Tuf {
                            source,
                            root_file,
                            yes,
                        }),
                } => {
                    let bytes = root_file
                        .as_ref()
                        .map(|r| {
                            std::fs::read(r).with_context(|| format!("reading {}", r.display()))
                        })
                        .transpose()?;
                    let question = match &bytes {
                        Some(b) => {
                            let r = openhub_core::tuf::parse_root(b)?;
                            format!(
                                "Trust root version {} (SHA-256 {}, expires {}) as the root of trust for update metadata? This replaces any trusted TUF metadata.",
                                r.signed.version,
                                sha256_hex(b),
                                r.signed.expires
                            )
                        }
                        None => format!(
                            "Switch to the TUF repository {}? Its first root must be signed by {} of the trusted catalogue keys.",
                            source.as_deref().unwrap_or("-"),
                            hub.config.threshold
                        ),
                    };
                    confirm(&question, yes)?;
                    let out = hub.use_tuf(source.as_deref(), bytes.as_deref(), Utc::now())?;
                    println!(
                        "update metadata now from {}\nroot version {} (SHA-256 {})\n{}\nverified {}",
                        out.source,
                        out.root_version,
                        out.root_sha256,
                        if out.explicit {
                            "root trusted explicitly".to_string()
                        } else {
                            format!("root accepted by catalogue keys {}", out.accepted_by.join(", "))
                        },
                        out.versions
                    );
                }
                Cmd::Trust { action } => {
                    let settings = match action {
                        None => Settings::default(),
                        Some(TrustCmd::Tuf { .. }) => unreachable!(),
                        Some(TrustCmd::Add { file }) => Settings {
                            add_key: Some(std::fs::read_to_string(&file)?),
                            ..Default::default()
                        },
                        Some(TrustCmd::Remove { key_id, yes }) => {
                            confirm(&format!("Stop trusting key {key_id}?"), yes)?;
                            Settings {
                                remove_key: Some(key_id),
                                ..Default::default()
                            }
                        }
                        Some(TrustCmd::Threshold { n }) => Settings {
                            threshold: Some(n),
                            ..Default::default()
                        },
                    };
                    service::configure(&cli.root, settings)?;
                    hub.reload()?;
                    if hub.config.format == openhub_core::Format::Tuf {
                        println!("update metadata: TUF repository");
                        match &hub.state.tuf {
                            Some(t) => {
                                for (name, r) in [
                                    ("root", &t.root),
                                    ("targets", &t.targets),
                                    ("snapshot", &t.snapshot),
                                    ("timestamp", &t.timestamp),
                                ] {
                                    println!(
                                        "{name:<10} version {:<6} expires {}  keys {} of {}",
                                        r.version,
                                        r.expires.format("%Y-%m-%d %H:%M UTC"),
                                        r.threshold,
                                        r.keys.len()
                                    );
                                }
                                println!(
                                    "verified {} from {}",
                                    t.verified_at.format("%Y-%m-%d %H:%M UTC"),
                                    t.source
                                );
                                if t.test_repository {
                                    println!("warning: this root is marked as a test repository with throw-away keys");
                                }
                            }
                            None => println!("not verified yet, run refresh"),
                        }
                        if !hub.config.trusted_keys.is_empty() {
                            println!("catalogue keys (used to accept the first root):");
                        }
                    }
                    for k in &hub.config.trusted_keys {
                        println!("{}", k.key_id);
                    }
                    if hub.config.format == openhub_core::Format::Signed {
                        println!(
                            "threshold {} of {}",
                            hub.config.threshold,
                            hub.config.trusted_keys.len()
                        );
                    }
                }
                Cmd::Config {
                    keep_installers,
                    proxy,
                    roots,
                    ca_file,
                    no_ca_file,
                    start_menu,
                } => {
                    let roots = roots
                        .map(|r| match r.as_str() {
                            "mozilla" => Ok(openhub_core::Roots::Mozilla),
                            "system" => Ok(openhub_core::Roots::System),
                            o => Err(anyhow::anyhow!("roots must be mozilla or system, got {o}")),
                        })
                        .transpose()?;
                    let ca_file = if no_ca_file {
                        Some(None)
                    } else {
                        ca_file
                            .map(|f| Some(std::path::absolute(f)).transpose())
                            .transpose()?
                    };
                    let s = Settings {
                        keep_installers,
                        proxy,
                        roots,
                        ca_file,
                        start_menu,
                        ..Default::default()
                    };
                    if s.keep_installers.is_some()
                        || s.proxy.is_some()
                        || s.roots.is_some()
                        || s.ca_file.is_some()
                        || s.start_menu.is_some()
                    {
                        service::configure(&cli.root, s)?;
                        hub.reload()?;
                    }
                    let n = &hub.config.network;
                    println!("keep_installers {}", hub.config.keep_installers);
                    println!("proxy {} ({})", n.proxy, n.proxy_label());
                    println!("roots {}", format!("{:?}", n.roots).to_lowercase());
                    println!(
                        "ca_file {}",
                        n.ca_file
                            .as_ref()
                            .map(|p| p.display().to_string())
                            .unwrap_or_else(|| "none".into())
                    );
                    println!("start_menu {}", hub.config.start_menu);
                }
                Cmd::Overview => {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&openhub_core::view::overview(
                            &hub,
                            Utc::now()
                        ))?
                    );
                }
                _ => unreachable!(),
            }
        }
    }
    Ok(())
}

fn dev(cmd: DevCmd) -> Result<()> {
    use openhub_core::tuf::dev::{DevRepo, Options, Opts};
    if std::env::var("OPENHUB_DEV_TOOLS").as_deref() != Ok("1") {
        bail!("dev commands create test repositories with throw-away keys; set OPENHUB_DEV_TOOLS=1 to use them");
    }
    match cmd {
        DevCmd::Init {
            dir,
            plain,
            root_key,
            root_threshold,
        } => {
            let root_keys = root_key
                .iter()
                .map(|p| Ok(decode_secret(&std::fs::read_to_string(p)?)?))
                .collect::<Result<Vec<_>>>()?;
            let generated = if root_keys.is_empty() { 3 } else { 0 };
            let threshold = root_threshold.unwrap_or(if root_keys.is_empty() {
                2
            } else {
                root_keys.len() as u64
            });
            std::fs::create_dir_all(&dir)?;
            let r = DevRepo::create(
                &dir,
                Options {
                    consistent: !plain,
                    root_keys,
                    root_threshold: threshold,
                    generated_root_keys: generated,
                    ..Options::default()
                },
            )?;
            println!(
                "test repository {}\nroot {}\n{}",
                r.source(),
                r.root_file(1).display(),
                r.warning
            );
        }
        DevCmd::Publish {
            dir,
            catalog,
            target,
        } => {
            let mut r = DevRepo::open(&dir)?;
            for t in &target {
                let name = t
                    .file_name()
                    .and_then(|n| n.to_str())
                    .context("target file name")?;
                r.add_target(name, &std::fs::read(t)?)?;
            }
            if let Some(c) = catalog {
                let bytes = std::fs::read(&c)?;
                serde_json::from_slice::<openhub_core::tuf::CatalogDocument>(&bytes)
                    .context("catalogue document (schema 2)")?;
                r.add_target(openhub_core::tuf::CATALOG_TARGET, &bytes)?;
            }
            r.publish()?;
            println!(
                "published targets {}, snapshot {}, timestamp {}",
                r.written["targets"].version,
                r.written["snapshot"].version,
                r.written["timestamp"].version
            );
        }
        DevCmd::Rotate {
            dir,
            role,
            keys,
            threshold,
        } => {
            let mut r = DevRepo::open(&dir)?;
            r.rotate(&role, keys, threshold, None)?;
            if r.written.contains_key("targets") {
                r.publish()?;
            }
            println!("root version {}", r.root_version);
        }
        DevCmd::Timestamp { dir } => {
            let mut r = DevRepo::open(&dir)?;
            r.write_timestamp(Opts::default())?;
            println!("timestamp {}", r.written["timestamp"].version);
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
