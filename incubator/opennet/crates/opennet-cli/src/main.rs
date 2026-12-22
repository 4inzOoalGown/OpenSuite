use anyhow::{bail, Context};
use clap::{Args, Parser, Subcommand};
use opennet_core::service::{Host, Wait};
use serde_json::{json, Value};
use std::path::PathBuf;

/// Network diagnostics for networks you are authorised to test. Every probe stays inside the confirmed scope and the rate limits.
#[derive(Parser)]
#[command(name = "opennet", version)]
struct Cli {
    /// Folder that holds opennet.sqlite
    #[arg(long, env = "OPENNET_DATA", global = true)]
    data: Option<PathBuf>,
    /// Print JSON instead of text
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum ScopeCmd {
    /// Show the scope and whether it is confirmed
    Show,
    /// Add a network (CIDR) or a single address; public addresses need --public
    Add {
        net: String,
        #[arg(long, default_value = "")]
        label: String,
        /// Confirm that you are authorised to test this public address
        #[arg(long)]
        public: bool,
    },
    /// Remove an entry
    Remove { net: String },
    /// Replace the scope with the private and loopback ranges
    Defaults,
    /// Confirm the scope: you are authorised to test every entry
    Confirm,
    /// Show whether a target is inside the scope (sends no probe)
    Test { target: String },
}

#[derive(Subcommand)]
enum TargetCmd {
    List,
    Add {
        name: String,
        address: String,
        #[arg(long = "port")]
        ports: Vec<u16>,
        #[arg(long)]
        monitor: bool,
        #[arg(long, default_value_t = 60)]
        interval: u64,
    },
    Remove {
        id: i64,
    },
}

#[derive(Args)]
struct SnmpArgs {
    target: String,
    #[arg(long, default_value_t = 161)]
    port: u16,
    /// 2c or 3
    #[arg(long, default_value = "2c")]
    version: String,
    /// Community for SNMPv2c (read-only)
    #[arg(long, env = "OPENNET_SNMP_COMMUNITY", default_value = "")]
    community: String,
    #[arg(long, default_value = "")]
    user: String,
    #[arg(long, default_value = "sha256")]
    auth_protocol: String,
    #[arg(
        long,
        env = "OPENNET_SNMP_AUTH_PASSWORD",
        default_value = "",
        hide_env_values = true
    )]
    auth_password: String,
    #[arg(long, default_value = "aes128")]
    priv_protocol: String,
    #[arg(
        long,
        env = "OPENNET_SNMP_PRIV_PASSWORD",
        default_value = "",
        hide_env_values = true
    )]
    priv_password: String,
}

#[derive(Subcommand)]
enum SnmpCmd {
    /// Read the system group or the given OIDs
    Get {
        #[command(flatten)]
        a: SnmpArgs,
        #[arg(long = "oid")]
        oids: Vec<String>,
    },
    /// Read a subtree (GETBULK, read-only)
    Walk {
        #[command(flatten)]
        a: SnmpArgs,
        #[arg(long, default_value = "1.3.6.1.2.1.1")]
        root: String,
        #[arg(long, default_value_t = 500)]
        max: usize,
    },
    /// Read the IF-MIB interface table
    Interfaces {
        #[command(flatten)]
        a: SnmpArgs,
    },
}

#[derive(Subcommand)]
enum BwCmd {
    /// Run a bandwidth server for another OpenNet to measure against
    Serve {
        #[arg(long, default_value = "127.0.0.1")]
        bind: String,
        #[arg(long, default_value_t = 47301)]
        port: u16,
        #[arg(long)]
        code: Option<String>,
        /// Stop after this many seconds (default: run until interrupted)
        #[arg(long)]
        duration: Option<u64>,
    },
    /// Measure against an OpenNet bandwidth server
    Run {
        peer: String,
        #[arg(long)]
        code: String,
        #[arg(long, default_value_t = 47301)]
        port: u16,
        #[arg(long, default_value = "up")]
        mode: String,
        #[arg(long, default_value_t = 5)]
        secs: u64,
    },
}

#[derive(Subcommand)]
enum Cmd {
    /// Version, data folder, ICMP and trace availability, limits
    Info,
    #[command(subcommand)]
    Scope(ScopeCmd),
    /// Show or lower the rate limits (they cannot exceed the built-in caps)
    Limits {
        #[arg(long)]
        rate: Option<u32>,
        #[arg(long)]
        concurrency: Option<u32>,
        #[arg(long)]
        host_interval_ms: Option<u64>,
        #[arg(long)]
        timeout_ms: Option<u64>,
    },
    #[command(subcommand)]
    Targets(TargetCmd),
    /// Connectivity check: ICMP echo where available, TCP connect to the listed ports
    Check {
        target: String,
        #[arg(long = "port")]
        ports: Vec<u16>,
    },
    /// Adapter, router, DNS and internet in one check
    Connection {
        /// Internet address for the last step; adds this one address to the confirmed scope (needs --confirm)
        #[arg(long)]
        internet: Option<String>,
        /// Yes, OpenNet may contact this address on each check
        #[arg(long, requires = "internet")]
        confirm: bool,
    },
    /// Outages of router and internet from the stored checks
    InternetLog {
        /// Monitor the router and the internet address every 60 s
        #[arg(long)]
        start: bool,
        /// Write the outages and the daily totals as CSV into this folder
        #[arg(long)]
        csv: Option<PathBuf>,
        /// Language of the CSV files: en or de
        #[arg(long, default_value = "en")]
        lang: String,
    },
    /// Latency series
    Latency {
        target: String,
        #[arg(long, default_value_t = 5)]
        count: u32,
        #[arg(long)]
        port: Option<u16>,
        #[arg(long, default_value = "auto")]
        method: String,
    },
    /// Route trace (unprivileged UDP on Linux, ICMP helper on Windows)
    Trace {
        target: String,
        #[arg(long, default_value_t = 30)]
        max_hops: u8,
    },
    /// DNS query against an in-scope server, or the system resolver with --system
    Dns {
        name: String,
        #[arg(long)]
        server: Option<String>,
        #[arg(long = "type", default_value = "A")]
        rtype: String,
        #[arg(long)]
        system: bool,
    },
    Interfaces,
    Routes,
    /// Neighbour (ARP) table and known devices
    Devices,
    #[command(subcommand)]
    Snmp(SnmpCmd),
    #[command(subcommand)]
    Bw(BwCmd),
    /// Availability history of a target
    History {
        id: i64,
        #[arg(long, default_value = "24h")]
        range: String,
    },
    /// Check the monitored targets that are due (with --once a single pass)
    Monitor {
        #[arg(long)]
        once: bool,
    },
    /// Inferred topology
    Topology,
    /// Write a Markdown and a JSON report into a folder
    Report {
        #[arg(long)]
        dir: PathBuf,
        #[arg(long, default_value = "24h")]
        range: String,
    },
    #[command(hide = true)]
    IpcServe,
    #[command(hide = true)]
    Ipc {
        cmd: String,
        #[arg(default_value = "{}")]
        args: String,
    },
}

fn default_data() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("XDG_DATA_HOME"))
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("org.openecosystem.opennet")
}

fn call(h: &Host, cmd: &str, args: Value) -> anyhow::Result<Value> {
    h.run(cmd, &args).map_err(|e| {
        let p = if e.params.is_empty() {
            String::new()
        } else {
            format!(" {}", Value::Object(e.params.clone()))
        };
        anyhow::anyhow!("{} [{}]{p}", e.message, e.code)
    })
}

fn s(v: &Value) -> String {
    match v {
        Value::Null => "–".into(),
        Value::String(x) => x.clone(),
        o => o.to_string(),
    }
}

fn ms(v: &Value) -> String {
    v.as_f64()
        .map(|x| format!("{x:.3} ms"))
        .unwrap_or_else(|| "–".into())
}

fn creds(a: &SnmpArgs) -> Value {
    json!({
        "version": a.version, "community": a.community, "user": a.user, "auth_protocol": a.auth_protocol,
        "auth_password": a.auth_password, "priv_protocol": a.priv_protocol, "priv_password": a.priv_password,
    })
}

fn print_scope(v: &Value) {
    println!(
        "Scope {}",
        if v["confirmed"] == true {
            "confirmed"
        } else {
            "NOT confirmed: no probe is sent until you run `opennet scope confirm`"
        }
    );
    for e in v["entries"].as_array().into_iter().flatten() {
        println!(
            "  {:<24} {:<12} {}",
            s(&e["net"]),
            s(&e["class"]),
            s(&e["label"])
        );
    }
}

fn entries(v: &Value) -> Vec<Value> {
    v["entries"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|e| json!({ "net": e["net"], "label": e["label"], "public": e["public"] }))
        .collect()
}

fn print_check(c: &Value) {
    println!(
        "{} ({}) {} via {}",
        s(&c["address"]),
        s(&c["resolved"]["ip"]),
        if c["up"] == true { "UP" } else { "DOWN" },
        s(&c["method"])
    );
    for p in c["probes"].as_array().into_iter().flatten() {
        let what = if p["method"] == "tcp" {
            format!("tcp/{}", s(&p["port"]))
        } else {
            "icmp".into()
        };
        println!("  {:<10} {:<12} {}", what, s(&p["state"]), ms(&p["rtt_ms"]));
    }
}

fn main() -> std::process::ExitCode {
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Error: {e}");
            std::process::ExitCode::FAILURE
        }
    }
}

fn run() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let data = cli.data.clone().unwrap_or_else(default_data);
    let h = Host::new(data, Wait::Foreground);
    let out = |v: &Value, text: &dyn Fn(&Value)| {
        if cli.json {
            println!("{}", serde_json::to_string_pretty(v).unwrap_or_default());
        } else {
            text(v);
        }
    };
    let pretty = |v: &Value| println!("{}", serde_json::to_string_pretty(v).unwrap_or_default());
    match cli.cmd {
        Cmd::IpcServe => {
            let data = cli.data.clone().unwrap_or_else(default_data);
            let h = Host::new(data, Wait::Background);
            h.start_monitor();
            let lock = std::sync::Arc::new(std::sync::Mutex::new(()));
            let mut jobs = Vec::new();
            for line in std::io::stdin().lines() {
                let line = line?;
                let req: Value = match serde_json::from_str(&line) {
                    Ok(v) => v,
                    Err(_) => continue,
                };
                let (h, lock) = (h.clone(), lock.clone());
                jobs.push(std::thread::spawn(move || {
                    let cmd = req["cmd"].as_str().unwrap_or_default().to_string();
                    let res = match h.dispatch(&cmd, &req["args"]) {
                        Ok(v) => json!({ "id": req["id"], "ok": v }),
                        Err(e) => json!({ "id": req["id"], "err": e }),
                    };
                    let _g = lock.lock().unwrap_or_else(|e| e.into_inner());
                    println!("{res}");
                }));
            }
            for j in jobs {
                let _ = j.join();
            }
        }
        Cmd::Ipc { cmd, args } => {
            let args: Value = serde_json::from_str(&args).context("ipc arguments must be JSON")?;
            let out = match h.dispatch(&cmd, &args) {
                Ok(v) => json!({ "ok": v }),
                Err(e) => json!({ "err": e }),
            };
            println!("{out}");
        }
        Cmd::Info => {
            let v = call(&h, "info", json!({}))?;
            out(&v, &|v| {
                println!("OpenNet {}", s(&v["version"]));
                println!("Data:   {}", s(&v["db"]));
                let i = &v["icmp"];
                if i["available"] == true {
                    println!("ICMP:   available ({})", s(&i["mechanism"]));
                } else {
                    println!(
                        "ICMP:   not available ({}; {}), TCP connect is used",
                        s(&i["reason"]),
                        s(&i["detail"])
                    );
                }
                println!(
                    "Trace:  {}",
                    if v["trace"]["available"] == true {
                        format!("available ({})", s(&v["trace"]["method"]))
                    } else {
                        format!("not available ({})", s(&v["trace"]["reason"]))
                    }
                );
                let l = &v["limits"];
                println!(
                    "Limits: {} probes/s, {} parallel, {} ms per host, timeout {} ms",
                    s(&l["rate"]),
                    s(&l["concurrency"]),
                    s(&l["host_interval_ms"]),
                    s(&l["timeout_ms"])
                );
                println!(
                    "Scope:  {} entries, {}",
                    s(&v["scope_entries"]),
                    if v["scope_confirmed"] == true {
                        "confirmed"
                    } else {
                        "not confirmed"
                    }
                );
            });
        }
        Cmd::Scope(sc) => {
            let cur = call(&h, "scope", json!({}))?;
            let v = match sc {
                ScopeCmd::Show => cur,
                ScopeCmd::Add { net, label, public } => {
                    let mut e = entries(&cur);
                    e.push(json!({ "net": net, "label": label, "public": public }));
                    call(&h, "scope_save", json!({ "entries": e, "confirm": false }))?
                }
                ScopeCmd::Remove { net } => {
                    let e: Vec<Value> = entries(&cur)
                        .into_iter()
                        .filter(|x| x["net"] != net.as_str())
                        .collect();
                    if e.len() == entries(&cur).len() {
                        bail!("{net} is not in the scope");
                    }
                    call(&h, "scope_save", json!({ "entries": e, "confirm": false }))?
                }
                ScopeCmd::Defaults => call(
                    &h,
                    "scope_save",
                    json!({ "entries": cur["defaults"], "confirm": false }),
                )?,
                ScopeCmd::Confirm => call(
                    &h,
                    "scope_save",
                    json!({ "entries": entries(&cur), "confirm": true }),
                )?,
                ScopeCmd::Test { target } => {
                    let v = call(&h, "scope_test", json!({ "target": target }))?;
                    out(&v, &|v| {
                        for a in v["addresses"].as_array().into_iter().flatten() {
                            println!(
                                "{:<40} {:<12} {}",
                                s(&a["ip"]),
                                s(&a["class"]),
                                if a["allowed"] == true {
                                    "in scope".into()
                                } else {
                                    format!("refused ({})", s(&a["reason"]))
                                }
                            );
                        }
                    });
                    return Ok(());
                }
            };
            out(&v, &print_scope);
        }
        Cmd::Limits {
            rate,
            concurrency,
            host_interval_ms,
            timeout_ms,
        } => {
            let cur = call(&h, "limits", json!({}))?;
            let mut l = cur["limits"].clone();
            let changed = rate.is_some()
                || concurrency.is_some()
                || host_interval_ms.is_some()
                || timeout_ms.is_some();
            if let Some(x) = rate {
                l["rate"] = json!(x)
            }
            if let Some(x) = concurrency {
                l["concurrency"] = json!(x)
            }
            if let Some(x) = host_interval_ms {
                l["host_interval_ms"] = json!(x)
            }
            if let Some(x) = timeout_ms {
                l["timeout_ms"] = json!(x)
            }
            let v = if changed {
                call(&h, "limits_save", json!({ "limits": l }))?
            } else {
                cur.clone()
            };
            out(&v, &|v| {
                let l = &v["limits"];
                println!("rate {} probes/s (cap {}), concurrency {} (cap {}), host interval {} ms (min {}), timeout {} ms",
                    s(&l["rate"]), s(&cur["caps"]["rate"]), s(&l["concurrency"]), s(&cur["caps"]["concurrency"]), s(&l["host_interval_ms"]), s(&cur["caps"]["host_interval_ms"]), s(&l["timeout_ms"]));
            });
        }
        Cmd::Targets(t) => match t {
            TargetCmd::List => {
                let v = call(&h, "targets", json!({}))?;
                out(&v, &|v| {
                    println!(
                        "{:>4}  {:<24} {:<28} {:<16} {:>9} {:>12}",
                        "ID", "NAME", "ADDRESS", "PORTS", "24H", "LAST RTT"
                    );
                    for x in v.as_array().into_iter().flatten() {
                        let t = &x["target"];
                        let ports = t["ports"]
                            .as_array()
                            .map(|a| a.iter().map(s).collect::<Vec<_>>().join(","))
                            .unwrap_or_default();
                        println!(
                            "{:>4}  {:<24} {:<28} {:<16} {:>9} {:>12}",
                            s(&t["id"]),
                            s(&t["name"]),
                            s(&t["address"]),
                            ports,
                            x["day"]["pct"]
                                .as_f64()
                                .map(|p| format!("{p:.1} %"))
                                .unwrap_or_else(|| "–".into()),
                            ms(&x["day"]["last_rtt_ms"])
                        );
                    }
                });
            }
            TargetCmd::Add {
                name,
                address,
                ports,
                monitor,
                interval,
            } => {
                let v = call(
                    &h,
                    "target_save",
                    json!({ "target": { "name": name, "address": address, "ports": ports, "monitor": monitor, "interval_s": interval } }),
                )?;
                out(&v, &|v| println!("added target {}", s(&v["id"])));
            }
            TargetCmd::Remove { id } => {
                call(&h, "target_delete", json!({ "id": id }))?;
                println!("removed target {id}");
            }
        },
        Cmd::Check { target, ports } => {
            let v = call(&h, "check", json!({ "address": target, "ports": ports }))?;
            out(&v, &print_check);
        }
        Cmd::Connection { internet, confirm } => {
            if let Some(a) = internet {
                call(
                    &h,
                    "connection_allow",
                    json!({ "address": a, "confirm": confirm }),
                )?;
            }
            let v = call(&h, "connection_check", json!({}))?;
            out(&v, &|v| {
                for x in v["steps"].as_array().into_iter().flatten() {
                    println!(
                        "{:<10} {:<10} {:<20} {:<16} {:<9} {}",
                        s(&x["id"]),
                        s(&x["status"]),
                        s(&x["code"]),
                        s(&x["address"]),
                        s(&x["method"]),
                        ms(&x["took_ms"])
                    );
                }
                println!(
                    "{}",
                    opennet_core::connection::explain(v["hint"].as_str().unwrap_or_default())
                );
            });
        }
        Cmd::InternetLog { start, csv, lang } => {
            let v = call(&h, if start { "netlog_start" } else { "netlog" }, json!({}))?;
            if let Some(dir) = csv {
                let dir = std::path::absolute(&dir).unwrap_or(dir);
                let v = call(&h, "netlog_export", json!({ "dir": dir, "lang": lang }))?;
                out(&v, &|v| println!("{}\n{}", s(&v["outages"]), s(&v["days"])));
                return Ok(());
            }
            out(&v, &|v| {
                let l = &v["log"];
                if l.is_null() {
                    println!("not set up; use --start");
                    return;
                }
                println!(
                    "router {}, internet {}, monitoring {}",
                    s(&v["router"]["address"]),
                    s(&v["internet"]["address"]),
                    if v["monitor"] == true { "on" } else { "off" }
                );
                for (n, t) in [
                    ("today", &l["days"][0]["totals"]),
                    ("7 days", &l["week"]),
                    ("30 days", &l["month"]),
                ] {
                    let d = |k: &str| opennet_core::netlog::duration(t[k].as_i64().unwrap_or(0));
                    println!(
                        "{n:<8} {} outages, internet away {}, router away {}, not measured {}, avg {}, worst {}",
                        s(&t["outages"]),
                        d("internet_ms"),
                        d("router_ms"),
                        d("unmeasured_ms"),
                        ms(&t["avg_ms"]),
                        ms(&t["max_ms"])
                    );
                }
                for o in l["outages"].as_array().into_iter().flatten() {
                    let (a, b) = (
                        o["from"].as_i64().unwrap_or(0),
                        o["to"].as_i64().unwrap_or(0),
                    );
                    println!(
                        "  {:<9} {}  {}",
                        s(&o["kind"]),
                        opennet_core::iso(a),
                        opennet_core::netlog::duration(b - a)
                    );
                }
            });
        }
        Cmd::Latency {
            target,
            count,
            port,
            method,
        } => {
            let v = call(
                &h,
                "latency",
                json!({ "address": target, "count": count, "port": port, "method": method }),
            )?;
            out(&v, &|v| {
                println!(
                    "{} {} via {}{}",
                    s(&v["address"]),
                    s(&v["ip"]),
                    s(&v["method"]),
                    v["port"]
                        .as_u64()
                        .map(|p| format!(" port {p}"))
                        .unwrap_or_default()
                );
                for (i, p) in v["samples"].as_array().into_iter().flatten().enumerate() {
                    println!(
                        "  {:>2}  {:<10} {}",
                        i + 1,
                        s(&p["state"]),
                        ms(&p["rtt_ms"])
                    );
                }
                let st = &v["stats"];
                println!(
                    "sent {} received {} loss {} % min {} avg {} max {} jitter {}",
                    s(&st["sent"]),
                    s(&st["received"]),
                    s(&st["loss_pct"]),
                    ms(&st["min_ms"]),
                    ms(&st["avg_ms"]),
                    ms(&st["max_ms"]),
                    ms(&st["jitter_ms"])
                );
            });
        }
        Cmd::Trace { target, max_hops } => {
            let v = call(
                &h,
                "trace",
                json!({ "address": target, "max_hops": max_hops }),
            )?;
            out(&v, &|v| {
                if let Some(u) = v["unavailable"].as_str() {
                    println!("route trace not available: {u} {}", s(&v["detail"]));
                    return;
                }
                println!(
                    "trace to {} ({}) via {}",
                    s(&v["target"]),
                    s(&v["ip"]),
                    s(&v["method"])
                );
                for hp in v["hops"].as_array().into_iter().flatten() {
                    println!(
                        "  {:>2}  {:<40} {:<12} {}",
                        s(&hp["ttl"]),
                        hp["ip"].as_str().unwrap_or("*"),
                        s(&hp["kind"]),
                        ms(&hp["rtt_ms"])
                    );
                }
                if v["reached"] != true {
                    println!("destination not reached");
                }
            });
        }
        Cmd::Dns {
            name,
            server,
            rtype,
            system,
        } => {
            if system {
                let v = call(&h, "dns_system", json!({ "name": name }))?;
                out(&v, &|v| {
                    println!(
                        "{} → {} ({}, system resolver)",
                        s(&v["name"]),
                        v["addresses"]
                            .as_array()
                            .map(|a| a.iter().map(s).collect::<Vec<_>>().join(", "))
                            .filter(|x| !x.is_empty())
                            .unwrap_or_else(|| s(&v["error"])),
                        ms(&v["rtt_ms"])
                    )
                });
            } else {
                let Some(server) = server else {
                    bail!("--server is required (or --system)")
                };
                let v = call(
                    &h,
                    "dns_query",
                    json!({ "server": server, "name": name, "rtype": rtype }),
                )?;
                out(&v, &|v| {
                    println!(
                        "{} {} @{}: {} via {} in {}",
                        s(&v["name"]),
                        s(&v["rtype"]),
                        s(&v["server"]),
                        s(&v["rcode"]),
                        s(&v["transport"]),
                        ms(&v["rtt_ms"])
                    );
                    for a in v["answers"].as_array().into_iter().flatten() {
                        println!(
                            "  {:<40} {:>6} {:<6} {}",
                            s(&a["name"]),
                            s(&a["ttl"]),
                            s(&a["rtype"]),
                            s(&a["data"])
                        );
                    }
                });
            }
        }
        Cmd::Interfaces => {
            let v = call(&h, "interfaces", json!({}))?;
            out(&v, &|v| {
                for i in v.as_array().into_iter().flatten() {
                    let addrs: Vec<String> = ["ipv4", "ipv6"]
                        .iter()
                        .flat_map(|k| i[*k].as_array().cloned().unwrap_or_default())
                        .map(|a| format!("{}/{}", s(&a["ip"]), s(&a["prefix"])))
                        .collect();
                    println!(
                        "{:<16} {:<6} {:<18} {}",
                        s(&i["name"]),
                        if i["up"] == true { "up" } else { "down" },
                        i["mac"].as_str().unwrap_or("-"),
                        addrs.join(" ")
                    );
                }
            });
        }
        Cmd::Routes => {
            let v = call(&h, "routes", json!({}))?;
            out(&v, &|v| {
                println!("source: {}", s(&v["source"]));
                for r in v["items"].as_array().into_iter().flatten() {
                    println!(
                        "{:<44} {:<28} {:<12} {}",
                        s(&r["destination"]),
                        r["gateway"].as_str().unwrap_or("on-link"),
                        s(&r["interface"]),
                        s(&r["metric"])
                    );
                }
            });
        }
        Cmd::Devices => {
            let v = call(&h, "devices", json!({}))?;
            out(&v, &|v| {
                for d in v["devices"].as_array().into_iter().flatten() {
                    println!(
                        "{:<40} {:<18} {:<10} {:<20} {}",
                        s(&d["ip"]),
                        d["mac"].as_str().unwrap_or("-"),
                        d["interface"].as_str().unwrap_or("-"),
                        s(&d["source"]),
                        if d["in_scope"] == true {
                            "in scope"
                        } else {
                            "out of scope"
                        }
                    );
                }
                if let Some(u) = v["unavailable"].as_str() {
                    println!("neighbour table not available: {u}");
                }
            });
        }
        Cmd::Snmp(c) => {
            let (cmd, args) = match c {
                SnmpCmd::Get { a, oids } => (
                    "snmp_get",
                    json!({ "target": a.target, "port": a.port, "creds": creds(&a), "oids": if oids.is_empty() { Value::Null } else { json!(oids) } }),
                ),
                SnmpCmd::Walk { a, root, max } => (
                    "snmp_walk",
                    json!({ "target": a.target, "port": a.port, "creds": creds(&a), "root": root, "max": max }),
                ),
                SnmpCmd::Interfaces { a } => (
                    "snmp_if",
                    json!({ "target": a.target, "port": a.port, "creds": creds(&a) }),
                ),
            };
            let v = call(&h, cmd, args)?;
            out(&v, &|v| {
                if let Some(rows) = v["interfaces"].as_array() {
                    for r in rows {
                        println!(
                            "{:>4} {:<24} {:<8} in {:>14} out {:>14}",
                            s(&r["index"]),
                            s(&r["descr"]),
                            s(&r["oper"]),
                            s(&r["in_octets"]),
                            s(&r["out_octets"])
                        );
                    }
                } else {
                    for b in v["varbinds"].as_array().into_iter().flatten() {
                        println!(
                            "{:<36} {:<12} {}",
                            b["name"]
                                .as_str()
                                .map(str::to_string)
                                .unwrap_or_else(|| s(&b["oid"])),
                            s(&b["kind"]),
                            s(&b["value"])
                        );
                    }
                }
                println!(
                    "{} requests{}",
                    s(&v["requests"]),
                    v["note"]
                        .as_str()
                        .map(|n| format!(", {n}"))
                        .unwrap_or_default()
                );
            });
        }
        Cmd::Bw(c) => match c {
            BwCmd::Serve {
                bind,
                port,
                code,
                duration,
            } => {
                let v = call(
                    &h,
                    "bw_server_start",
                    json!({ "bind": bind, "port": port, "code": code }),
                )?;
                println!(
                    "bandwidth server on {} — code {}",
                    s(&v["server"]["addr"]),
                    s(&v["server"]["code"])
                );
                let start = std::time::Instant::now();
                let mut seen = 0;
                loop {
                    std::thread::sleep(std::time::Duration::from_millis(250));
                    let st = call(&h, "bw_server", json!({}))?;
                    let ss = st["server"]["sessions"]
                        .as_array()
                        .cloned()
                        .unwrap_or_default();
                    for x in ss.iter().skip(seen) {
                        println!(
                            "{} {} {} bytes in {} ({})",
                            s(&x["peer"]),
                            s(&x["mode"]),
                            s(&x["bytes"]),
                            ms(&x["ms"]),
                            s(&x["result"])
                        );
                    }
                    seen = ss.len();
                    if duration.is_some_and(|d| start.elapsed().as_secs() >= d) {
                        break;
                    }
                }
                call(&h, "bw_server_stop", json!({}))?;
            }
            BwCmd::Run {
                peer,
                code,
                port,
                mode,
                secs,
            } => {
                let v = call(
                    &h,
                    "bw_run",
                    json!({ "peer": peer, "code": code, "port": port, "mode": mode, "secs": secs }),
                )?;
                out(&v, &|v| {
                    println!(
                        "{} {}: {} bytes in {} = {} Mbit/s (measured by {})",
                        s(&v["peer"]),
                        s(&v["mode"]),
                        s(&v["bytes"]),
                        ms(&v["ms"]),
                        s(&v["mbps"]),
                        s(&v["measured_by"])
                    )
                });
            }
        },
        Cmd::History { id, range } => {
            let v = call(&h, "history", json!({ "id": id, "range": range }))?;
            out(&v, &|v| {
                let a = &v["availability"];
                println!(
                    "{} ({}): {} checks, {} up, availability {}",
                    s(&v["target"]["name"]),
                    s(&v["range"]),
                    s(&a["checks"]),
                    s(&a["up"]),
                    a["pct"]
                        .as_f64()
                        .map(|p| format!("{p:.2} %"))
                        .unwrap_or_else(|| "no data".into())
                );
                for c in v["checks"].as_array().into_iter().flatten() {
                    println!(
                        "  {:<24} {:<5} {:<9} {}",
                        opennet_core::iso(c["at"].as_i64().unwrap_or(0)),
                        if c["up"] == true { "up" } else { "down" },
                        s(&c["method"]),
                        ms(&c["rtt_ms"])
                    );
                }
            });
        }
        Cmd::Monitor { once } => loop {
            let v = call(&h, "monitor_pass", json!({}))?;
            for c in v.as_array().into_iter().flatten() {
                if cli.json {
                    println!("{c}")
                } else {
                    print_check(c)
                }
            }
            if once {
                break;
            }
            std::thread::sleep(std::time::Duration::from_secs(5));
        },
        Cmd::Topology => pretty(&call(&h, "topology", json!({}))?),
        Cmd::Report { dir, range } => {
            let dir = std::path::absolute(&dir).unwrap_or(dir);
            let v = call(&h, "report_export", json!({ "dir": dir, "range": range }))?;
            out(&v, &|v| {
                println!("{}\n{}", s(&v["markdown"]), s(&v["json"]))
            });
        }
    }
    Ok(())
}
