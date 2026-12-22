use anyhow::{anyhow, bail, Context};
use clap::{Parser, Subcommand, ValueEnum};
use opendns_core::config::{
    self, Category, Config, FilterList, Group, GroupPolicy, ListKind, ListSource, LocalRecord,
    RecordType, Upstream, UpstreamKind,
};
use opendns_core::pause;
use opendns_core::server::{Options, ServerHandle};
use opendns_core::service::Host;
use serde_json::{json, Value};
use std::path::PathBuf;

/// Self-hosted DNS resolver with blocklists, local records, per-device policies and privacy-preserving statistics
#[derive(Parser)]
#[command(name = "opendns", version)]
struct Cli {
    /// Folder that holds config.json, opendns.db and the downloaded lists
    #[arg(long, env = "OPENDNS_DATA", global = true)]
    data: Option<PathBuf>,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Clone, Copy, ValueEnum)]
enum Kind {
    Udp,
    Tcp,
    Tls,
    Https,
}

#[derive(Clone, Copy, ValueEnum)]
enum Cat {
    Ads,
    Tracking,
    Malware,
    Other,
}

impl From<Cat> for Category {
    fn from(c: Cat) -> Category {
        match c {
            Cat::Ads => Category::Ads,
            Cat::Tracking => Category::Tracking,
            Cat::Malware => Category::Malware,
            Cat::Other => Category::Other,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum Rt {
    A,
    Aaaa,
    Cname,
}

#[derive(Subcommand)]
enum Cmd {
    /// Run the DNS service in the foreground until Ctrl+C (headless, for use as a system service)
    Serve {
        /// Override the listen address for this run, for example 127.0.0.1:5335
        #[arg(long)]
        listen: Option<String>,
        /// Allow listening on a wildcard or public address, or allowing public client ranges
        #[arg(long)]
        confirm_public_exposure: bool,
    },
    /// Show whether the service runs, its counters and upstream health
    Status {
        #[arg(long)]
        json: bool,
    },
    /// Check the configuration file and the exposure rules
    Check,
    /// Print the configuration as JSON
    Config,
    /// Set the listen address and port
    Listen {
        address: String,
        port: u16,
        /// Do not listen on TCP
        #[arg(long)]
        no_tcp: bool,
    },
    /// Replace the allowed client ranges (CIDR), for example 192.168.1.0/24
    Clients {
        #[arg(required = true)]
        ranges: Vec<String>,
    },
    /// Add or replace an upstream server
    UpstreamAdd {
        id: String,
        #[arg(long, value_enum)]
        kind: Kind,
        /// IP address and port (udp, tcp, tls)
        #[arg(long, default_value = "")]
        address: String,
        /// TLS server name to verify (tls)
        #[arg(long, default_value = "")]
        server_name: String,
        /// https:// address (https)
        #[arg(long, default_value = "")]
        url: String,
        /// IP address used to reach the DoH host without a DNS lookup (https)
        #[arg(long, default_value = "")]
        bootstrap: String,
        #[arg(long, default_value = "")]
        name: String,
    },
    /// Remove an upstream server
    UpstreamRemove { id: String },
    /// Add or replace a filter list (downloaded only from https:// addresses, or read from a local file)
    ListAdd {
        id: String,
        #[arg(long)]
        name: String,
        #[arg(long, conflicts_with = "file")]
        url: Option<String>,
        #[arg(long)]
        file: Option<PathBuf>,
        #[arg(long, value_enum, default_value = "ads")]
        category: Cat,
        /// The list allows domains instead of blocking them
        #[arg(long)]
        allowlist: bool,
    },
    /// Remove a filter list and its stored copy
    ListRemove { id: String },
    /// Show the filter lists and their last update
    Lists,
    /// Download or read the filter lists now (all enabled lists, or one)
    Update { id: Option<String> },
    /// Block a domain and its subdomains for everyone (*.x.y blocks only subdomains)
    Block { domain: String },
    /// Allow a domain even if a list blocks it
    Allow { domain: String },
    /// Remove a domain from the own block and allow rules
    Unrule { domain: String },
    /// Add a local record
    RecordAdd {
        name: String,
        #[arg(value_enum)]
        rtype: Rt,
        value: String,
        #[arg(long, default_value_t = 300)]
        ttl: u32,
    },
    /// Remove all local records of a name
    RecordRemove { name: String },
    /// Add or replace a client group with its own filter policy
    GroupAdd {
        id: String,
        #[arg(long)]
        name: String,
        /// Client address or CIDR range (repeat)
        #[arg(long = "client", required = true)]
        clients: Vec<String>,
        /// Categories that are blocked for this group (repeat); none means every category
        #[arg(long = "category", value_enum)]
        categories: Vec<Cat>,
        /// Do not filter at all for this group
        #[arg(long)]
        no_blocking: bool,
    },
    /// Remove a client group
    GroupRemove { id: String },
    /// Pause filtering; it starts again by itself
    Pause {
        #[arg(value_parser = pause::LENGTHS)]
        length: String,
        /// Only this client group (its ID, or "default")
        #[arg(long)]
        group: Option<String>,
    },
    /// End every pause now, or only the one of a group ("*" for the one of all devices)
    Resume {
        #[arg(long)]
        group: Option<String>,
    },
    /// Explain step by step how a domain is handled for a client (sends nothing upstream)
    Explain {
        domain: String,
        #[arg(long)]
        client: Option<String>,
        /// Explain for a client group instead of a client address
        #[arg(long, conflicts_with = "client")]
        group: Option<String>,
    },
    /// Send a query to the running service
    Query {
        domain: String,
        #[arg(long, default_value = "A")]
        r#type: String,
    },
    /// Recent queries from the log
    Log {
        #[arg(long, default_value_t = 50)]
        limit: usize,
        /// forwarded, cached, blocked, local, refused, failed, rejected
        #[arg(long, default_value = "")]
        outcome: String,
        #[arg(long, default_value = "")]
        search: String,
    },
    /// Aggregated statistics
    Stats {
        #[arg(long, default_value_t = 24)]
        hours: i64,
        #[arg(long)]
        json: bool,
    },
    /// Delete the query log (and with --stats the statistics)
    ClearLog {
        #[arg(long)]
        stats: bool,
    },
    #[command(hide = true)]
    Ipc {
        cmd: String,
        #[arg(default_value = "{}")]
        args: String,
    },
}

fn call(h: &Host, cmd: &str, args: Value) -> anyhow::Result<Value> {
    h.run(cmd, &args).map_err(|e| anyhow!("{e} ({})", e.code))
}

fn mutate(h: &Host, f: impl FnOnce(&mut Config) -> anyhow::Result<()>) -> anyhow::Result<Config> {
    let mut c = config::load(&h.data).map_err(|e| anyhow!("{e}"))?;
    let rev = c.revision;
    f(&mut c)?;
    let v = call(h, "save_config", json!({ "config": c, "revision": rev }))?;
    Ok(serde_json::from_value(v)?)
}

fn count(v: &Value) -> String {
    v.as_i64()
        .map(|n| n.to_string())
        .unwrap_or_else(|| "-".into())
}

fn time(ms: Option<i64>) -> String {
    ms.map(opendns_core::iso).unwrap_or_else(|| "never".into())
}

fn print_pauses(v: &Value) {
    for p in v["pauses"].as_array().into_iter().flatten() {
        let left = p["left_ms"].as_i64().unwrap_or(0) / 1000;
        println!(
            "filtering paused for {} until {} ({}:{:02}:{:02} left)",
            match p["group"].as_str().unwrap_or("") {
                pause::ALL => "all devices".into(),
                g => format!("group {g}"),
            },
            time(p["until"].as_i64()),
            left / 3600,
            left % 3600 / 60,
            left % 60
        );
    }
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let data = cli
        .data
        .clone()
        .unwrap_or_else(opendns_core::default_data_dir);
    let h = Host::system(data.clone(), false);
    match cli.cmd {
        Cmd::Ipc { cmd, args } => {
            let args: Value = serde_json::from_str(&args).context("ipc arguments must be JSON")?;
            let out = match h.dispatch(&cmd, &args) {
                Ok(v) => json!({ "ok": v }),
                Err(e) => json!({ "err": e }),
            };
            println!("{out}");
        }
        Cmd::Serve {
            listen,
            confirm_public_exposure,
        } => {
            let mut c = config::load(&data).map_err(|e| anyhow!("{e}"))?;
            if let Some(l) = listen {
                let a = config::parse_socket("listen", &l, c.listen.port)
                    .map_err(|e| anyhow!("{e}"))?;
                c.listen.address = a.ip().to_string();
                c.listen.port = a.port();
            }
            let opts = Options {
                confirm_public: confirm_public_exposure,
                ..Options::service()
            };
            let s = ServerHandle::start_with(&data, c, opts).map_err(|e| {
                let mut m = format!("{e} ({})", e.code);
                if e.params.get("hint").and_then(Value::as_str) == Some("privileged_port") {
                    m.push_str(
                        "\nports below 1024 need extra rights; see the README section \"Port 53\"",
                    );
                }
                anyhow!(m)
            })?;
            println!(
                "OpenDNS {} listening on udp {}{}",
                opendns_core::VERSION,
                s.udp_addr,
                s.tcp_addr
                    .map(|t| format!(" and tcp {t}"))
                    .unwrap_or_default()
            );
            println!("data folder {}", data.display());
            s.wait_for_signal();
            println!("stopping");
            s.stop();
        }
        Cmd::Status { json } => {
            let v = call(&h, "status", json!({}))?;
            if json {
                println!("{}", serde_json::to_string_pretty(&v)?);
            } else {
                let s = &v["server"];
                match v["mode"].as_str() {
                    Some("external") | Some("in_process") => {
                        println!(
                            "running (pid {}), udp {} tcp {}",
                            s["pid"],
                            s["udp"].as_str().unwrap_or("-"),
                            s["tcp"].as_str().unwrap_or("-")
                        );
                        let c = &s["counters"];
                        println!(
                            "queries {}  forwarded {}  cached {}  blocked {}  local {}  refused {}  rate limited {}  failed {}",
                            c["total"], c["forwarded"], c["cached"], c["blocked"], c["local"], c["refused"], c["rate_limited"], c["failed"]
                        );
                        println!(
                            "cache {} entries; filter entries {}",
                            s["cache"]["entries"], s["filters"]["entries"]
                        );
                        for u in s["upstreams"].as_array().into_iter().flatten() {
                            println!(
                                "upstream {:<16} ok {:>6} failed {:>6} {}",
                                u["id"].as_str().unwrap_or(""),
                                u["ok"],
                                u["fail"],
                                u["last_error"].as_str().unwrap_or("")
                            );
                        }
                        if s["restart_required"] == json!(true) {
                            println!(
                                "the listen settings changed: restart the service to apply them"
                            );
                        }
                    }
                    Some("stale") => println!(
                        "not running (last heartbeat {})",
                        time(s["heartbeat"].as_i64())
                    ),
                    _ => println!("not running"),
                }
                print_pauses(&v);
                if v["exposure"]["ok"] == json!(false) {
                    println!(
                        "configuration problem: {}",
                        v["exposure"]["error"]["message"].as_str().unwrap_or("")
                    );
                }
            }
        }
        Cmd::Check => {
            let c = config::load(&data).map_err(|e| anyhow!("{e} ({})", e.code))?;
            config::validate(&c).map_err(|e| anyhow!("{e} ({})", e.code))?;
            let s = opendns_core::exposure::check(&c.listen, &c.exposure, false)
                .map_err(|e| anyhow!("{e}"))?;
            println!(
                "configuration valid: listen {}:{} ({:?}), {} allowed client ranges",
                c.listen.address,
                c.listen.port,
                s.bind_scope,
                s.clients.len()
            );
        }
        Cmd::Config => println!(
            "{}",
            serde_json::to_string_pretty(&config::load(&data).map_err(|e| anyhow!("{e}"))?)?
        ),
        Cmd::Listen {
            address,
            port,
            no_tcp,
        } => {
            mutate(&h, |c| {
                c.listen.address = address;
                c.listen.port = port;
                c.listen.tcp = !no_tcp;
                Ok(())
            })?;
            println!("saved; restart the service to apply");
        }
        Cmd::Clients { ranges } => {
            mutate(&h, |c| {
                c.exposure.allowed_clients = ranges;
                Ok(())
            })?;
            println!("saved");
        }
        Cmd::UpstreamAdd {
            id,
            kind,
            address,
            server_name,
            url,
            bootstrap,
            name,
        } => {
            mutate(&h, |c| {
                let u = Upstream {
                    id: id.clone(),
                    name: if name.is_empty() { id.clone() } else { name },
                    kind: match kind {
                        Kind::Udp => UpstreamKind::Udp,
                        Kind::Tcp => UpstreamKind::Tcp,
                        Kind::Tls => UpstreamKind::Tls,
                        Kind::Https => UpstreamKind::Https,
                    },
                    address,
                    server_name,
                    url,
                    bootstrap,
                    enabled: true,
                };
                match c.upstreams.iter_mut().find(|x| x.id == id) {
                    Some(x) => *x = u,
                    None => c.upstreams.push(u),
                }
                Ok(())
            })?;
            println!("saved upstream {id}");
        }
        Cmd::UpstreamRemove { id } => {
            mutate(&h, |c| {
                let n = c.upstreams.len();
                c.upstreams.retain(|u| u.id != id);
                if n == c.upstreams.len() {
                    bail!("no upstream {id}");
                }
                Ok(())
            })?;
            println!("removed upstream {id}");
        }
        Cmd::ListAdd {
            id,
            name,
            url,
            file,
            category,
            allowlist,
        } => {
            mutate(&h, |c| {
                let (source, url, path) = match (url, file) {
                    (Some(u), None) => (ListSource::Url, u, String::new()),
                    (None, Some(f)) => (
                        ListSource::File,
                        String::new(),
                        std::path::absolute(&f)?.display().to_string(),
                    ),
                    _ => bail!("give --url or --file"),
                };
                let l = FilterList {
                    id: id.clone(),
                    name,
                    kind: if allowlist {
                        ListKind::Allow
                    } else {
                        ListKind::Block
                    },
                    category: category.into(),
                    source,
                    url,
                    path,
                    enabled: true,
                };
                match c.lists.iter_mut().find(|x| x.id == id) {
                    Some(x) => *x = l,
                    None => c.lists.push(l),
                }
                Ok(())
            })?;
            println!("saved list {id}; run `opendns update {id}` to load it");
        }
        Cmd::ListRemove { id } => {
            mutate(&h, |c| {
                let n = c.lists.len();
                c.lists.retain(|l| l.id != id);
                if n == c.lists.len() {
                    bail!("no list {id}");
                }
                Ok(())
            })?;
            println!("removed list {id}");
        }
        Cmd::Lists => {
            let v = call(&h, "lists", json!({}))?;
            println!(
                "{:<20} {:<6} {:<9} {:>9} {:<21} STATUS",
                "ID", "KIND", "CATEGORY", "ENTRIES", "UPDATED"
            );
            for x in v["lists"].as_array().into_iter().flatten() {
                let l = &x["list"];
                let s = &x["state"];
                println!(
                    "{:<20} {:<6} {:<9} {:>9} {:<21} {}",
                    l["id"].as_str().unwrap_or(""),
                    l["kind"].as_str().unwrap_or(""),
                    l["category"].as_str().unwrap_or(""),
                    count(&s["entries"]),
                    time(s["updated_at"].as_i64()),
                    s["error"]
                        .as_str()
                        .map(|e| format!("last attempt failed: {e}"))
                        .unwrap_or_else(|| if l["enabled"] == json!(true) {
                            "ok".into()
                        } else {
                            "disabled".into()
                        })
                );
            }
        }
        Cmd::Update { id } => {
            let v = call(&h, "update_lists", json!({ "id": id }))?;
            let mut failed = false;
            for r in v["results"].as_array().into_iter().flatten() {
                let o = r["outcome"].as_str().unwrap_or("");
                failed |= o == "failed";
                println!(
                    "{:<20} {:<13} {}",
                    r["id"].as_str().unwrap_or(""),
                    o,
                    match o {
                        "failed" => format!(
                            "{}{}",
                            r["error"].as_str().unwrap_or(""),
                            if r["kept_previous"] == json!(true) {
                                " (previous copy kept)"
                            } else {
                                ""
                            }
                        ),
                        _ => format!("{} entries", count(&r["entries"])),
                    }
                );
            }
            if failed {
                std::process::exit(2);
            }
        }
        Cmd::Block { domain } => {
            call(&h, "add_rule", json!({ "kind": "block", "rule": domain }))?;
            println!("blocked {domain}");
        }
        Cmd::Allow { domain } => {
            call(&h, "add_rule", json!({ "kind": "allow", "rule": domain }))?;
            println!("allowed {domain}");
        }
        Cmd::Unrule { domain } => {
            let base = domain.trim().trim_start_matches("*.");
            for kind in ["block", "allow"] {
                for rule in [base.to_string(), format!("*.{base}")] {
                    call(&h, "remove_rule", json!({ "kind": kind, "rule": rule }))?;
                }
            }
            println!("removed rules for {domain}");
        }
        Cmd::RecordAdd {
            name,
            rtype,
            value,
            ttl,
        } => {
            mutate(&h, |c| {
                c.records.push(LocalRecord {
                    name: name.clone(),
                    rtype: match rtype {
                        Rt::A => RecordType::A,
                        Rt::Aaaa => RecordType::AAAA,
                        Rt::Cname => RecordType::CNAME,
                    },
                    value,
                    ttl,
                });
                Ok(())
            })?;
            println!("added record for {name}");
        }
        Cmd::RecordRemove { name } => {
            let n = opendns_core::domain::normalize(&name)
                .ok_or_else(|| anyhow!("not a domain: {name}"))?;
            mutate(&h, |c| {
                c.records.retain(|r| {
                    opendns_core::domain::normalize(&r.name).as_deref() != Some(n.as_str())
                });
                Ok(())
            })?;
            println!("removed records of {name}");
        }
        Cmd::GroupAdd {
            id,
            name,
            clients,
            categories,
            no_blocking,
        } => {
            mutate(&h, |c| {
                let g = Group {
                    id: id.clone(),
                    name,
                    clients,
                    policy: GroupPolicy {
                        blocking: !no_blocking,
                        categories: if categories.is_empty() {
                            config::CATEGORIES.to_vec()
                        } else {
                            categories.into_iter().map(Into::into).collect()
                        },
                    },
                };
                match c.groups.iter_mut().find(|x| x.id == id) {
                    Some(x) => *x = g,
                    None => c.groups.push(g),
                }
                Ok(())
            })?;
            println!("saved group {id}");
        }
        Cmd::GroupRemove { id } => {
            mutate(&h, |c| {
                c.groups.retain(|g| g.id != id);
                Ok(())
            })?;
            println!("removed group {id}");
        }
        Cmd::Pause { length, group } => {
            let v = call(&h, "pause", json!({ "length": length, "group": group }))?;
            print_pauses(&v);
        }
        Cmd::Resume { group } => {
            let v = call(&h, "resume", json!({ "group": group }))?;
            println!("filtering resumed");
            print_pauses(&v);
        }
        Cmd::Explain {
            domain,
            client,
            group,
        } => {
            let v = call(
                &h,
                "explain",
                json!({ "name": domain, "client": client, "group": group }),
            )?;
            println!("{}", serde_json::to_string_pretty(&v)?);
        }
        Cmd::Query { domain, r#type } => {
            let v = call(&h, "lookup", json!({ "name": domain, "type": r#type }))?;
            println!(
                "{} from {} in {:.1} ms{}",
                v["rcode"].as_str().unwrap_or(""),
                v["server"].as_str().unwrap_or(""),
                v["elapsed_ms"].as_f64().unwrap_or(0.0),
                if v["truncated"] == json!(true) {
                    " (truncated)"
                } else {
                    ""
                }
            );
            for a in v["answers"].as_array().into_iter().flatten() {
                println!(
                    "{} {} {} {}",
                    a["name"].as_str().unwrap_or(""),
                    a["ttl"],
                    a["type"].as_str().unwrap_or(""),
                    a["data"].as_str().unwrap_or("")
                );
            }
        }
        Cmd::Log {
            limit,
            outcome,
            search,
        } => {
            let v = call(
                &h,
                "querylog",
                json!({ "filter": { "limit": limit, "outcome": outcome, "q": search } }),
            )?;
            for r in v["rows"].as_array().into_iter().flatten() {
                println!(
                    "{} {:<18} {:<34} {:<5} {:<12} {}",
                    opendns_core::iso(r["ts"].as_i64().unwrap_or(0)),
                    r["client"].as_str().unwrap_or("-"),
                    r["qname"].as_str().unwrap_or(""),
                    r["qtype"].as_str().unwrap_or(""),
                    r["outcome"].as_str().unwrap_or(""),
                    r["rule"].as_str().or(r["upstream"].as_str()).unwrap_or("")
                );
            }
        }
        Cmd::Stats { hours, json } => {
            let v = call(&h, "stats", json!({ "hours": hours }))?;
            if json {
                println!("{}", serde_json::to_string_pretty(&v)?);
            } else {
                for (title, key) in [
                    ("outcomes", "outcomes"),
                    ("top domains", "domains"),
                    ("top blocked", "blocked"),
                    ("groups", "groups"),
                    ("categories", "categories"),
                ] {
                    println!("{title}:");
                    for c in v[key].as_array().into_iter().flatten().take(10) {
                        println!("  {:>8}  {}", c["n"], c["key"].as_str().unwrap_or(""));
                    }
                }
            }
        }
        Cmd::ClearLog { stats } => {
            let v = call(&h, "clear_log", json!({ "stats": stats }))?;
            println!(
                "deleted {} log rows and {} statistics rows",
                v["log_rows"], v["stats_rows"]
            );
        }
    }
    Ok(())
}
