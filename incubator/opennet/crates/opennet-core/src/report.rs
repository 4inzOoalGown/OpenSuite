use crate::limits::Limits;
use crate::netlog;
use crate::service::Host;
use crate::{iso, local, now_ms, probe, stamp, store, trace, Error, Result};
use serde::Serialize;
use serde_json::{json, Value};
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};

pub const FORMAT: &str = "opennet-report";

fn range_ms(range: &str) -> Result<i64> {
    Ok(match range {
        "1h" => 3_600_000,
        "24h" => 86_400_000,
        "7d" => 7 * 86_400_000,
        "30d" => 30 * 86_400_000,
        "90d" => 90 * 86_400_000,
        _ => return Err(Error::invalid("range", format!("unknown range {range}"))),
    })
}

pub fn build(h: &Host, range: &str) -> Result<Value> {
    let now = now_ms();
    let from = now - range_ms(range)?;
    let c = h.conn()?;
    let scope = h.scope()?;
    let mut targets = Vec::new();
    for t in store::targets(&c)? {
        let checks = store::checks(&c, t.id, from, 300_000)?;
        let rtts: Vec<f64> = checks
            .iter()
            .filter(|x| x.up)
            .filter_map(|x| x.rtt_ms)
            .collect();
        let outages = checks.windows(2).filter(|w| w[0].up && !w[1].up).count()
            + usize::from(checks.first().is_some_and(|x| !x.up));
        targets.push(json!({
            "id": t.id,
            "name": t.name,
            "address": t.address,
            "ports": t.ports,
            "monitor": t.monitor,
            "interval_s": t.interval_s,
            "range": store::availability(&c, t.id, from)?,
            "day": store::availability(&c, t.id, now - 86_400_000)?,
            "week": store::availability(&c, t.id, now - 7 * 86_400_000)?,
            "rtt_min_ms": rtts.iter().copied().reduce(f64::min),
            "rtt_max_ms": rtts.iter().copied().reduce(f64::max),
            "down_periods": outages,
            "methods": checks.iter().filter_map(|x| x.method.clone()).collect::<std::collections::BTreeSet<_>>(),
        }));
    }
    let logs = |k: &str, n: usize| -> Result<Vec<Value>> {
        Ok(store::logs(&c, Some(k), n)?
            .into_iter()
            .filter(|l| l.at >= from)
            .map(|l| json!({ "at": l.at, "time": iso(l.at), "target": l.target, "summary": l.summary, "data": l.data }))
            .collect())
    };
    let routes = local::routes();
    let resolvers = local::resolvers();
    let topo = h.topology()?;
    Ok(json!({
        "format": FORMAT,
        "version": 1,
        "app_version": env!("CARGO_PKG_VERSION"),
        "generated_at": iso(now),
        "generated_ms": now,
        "range": range,
        "from": iso(from),
        "os": if cfg!(windows) { "windows" } else if cfg!(target_os = "macos") { "macos" } else { "linux" },
        "scope": { "confirmed": scope.confirmed, "confirmed_at": scope.confirmed_at.map(iso), "entries": scope.entries },
        "limits": h.limiter().limits(),
        "caps": Limits::caps(),
        "icmp": probe::icmp_status(),
        "trace": trace::status(),
        "interfaces": local::interfaces(),
        "routes": routes,
        "resolvers": resolvers,
        "targets": targets,
        "connection": logs("connection", 50)?,
        "internet_log": netlog::for_report(h, from, if range == "90d" { 90 } else { netlog::DAYS })?,
        "traces": logs("trace", 50)?,
        "latency": logs("latency", 50)?,
        "dns": logs("dns", 50)?,
        "bandwidth": logs("bandwidth", 20)?,
        "snmp": logs("snmp", 20)?,
        "topology": { "nodes": topo.nodes.len(), "edges": topo.edges.len(), "inferred": topo.inferred },
        "probes_issued_this_session": h.limiter().issued(),
    }))
}

fn cell(v: &Value) -> String {
    match v {
        Value::Null => "–".into(),
        Value::String(s) => s.replace('|', "\\|").replace('\n', " "),
        Value::Bool(b) => {
            if *b {
                "yes".into()
            } else {
                "no".into()
            }
        }
        other => other.to_string(),
    }
}

fn pct(v: &Value) -> String {
    v.as_f64()
        .map(|p| format!("{p:.2} %"))
        .unwrap_or_else(|| "no data".into())
}

fn msv(v: &Value) -> String {
    v.as_f64()
        .map(|p| format!("{p:.3} ms"))
        .unwrap_or_else(|| "–".into())
}

pub fn markdown(r: &Value) -> String {
    let mut s = String::new();
    let _ = writeln!(s, "# OpenNet diagnostic report\n");
    let _ = writeln!(s, "- Generated: {} (UTC)", cell(&r["generated_at"]));
    let _ = writeln!(
        s,
        "- Period: {} (from {})",
        cell(&r["range"]),
        cell(&r["from"])
    );
    let _ = writeln!(
        s,
        "- OpenNet {} on {}",
        cell(&r["app_version"]),
        cell(&r["os"])
    );
    let icmp = &r["icmp"];
    let _ = writeln!(
        s,
        "- ICMP echo: {}",
        if icmp["available"] == true {
            format!("available ({})", cell(&icmp["mechanism"]))
        } else {
            format!(
                "not available ({}{}); TCP connect is used instead",
                cell(&icmp["reason"]),
                icmp["detail"]
                    .as_str()
                    .map(|d| format!(", {d}"))
                    .unwrap_or_default()
            )
        }
    );
    let tr = &r["trace"];
    let _ = writeln!(
        s,
        "- Route trace: {}",
        if tr["available"] == true {
            format!("available ({})", cell(&tr["method"]))
        } else {
            format!("not available ({})", cell(&tr["reason"]))
        }
    );
    let l = &r["limits"];
    let _ = writeln!(
        s,
        "- Rate limits: {} probes/s, {} parallel, {} ms between probes to the same host, timeout {} ms",
        cell(&l["rate"]), cell(&l["concurrency"]), cell(&l["host_interval_ms"]), cell(&l["timeout_ms"])
    );
    let _ = writeln!(s, "\n## Scope\n");
    let _ = writeln!(
        s,
        "Confirmed: {}{}\n",
        cell(&r["scope"]["confirmed"]),
        r["scope"]["confirmed_at"]
            .as_str()
            .map(|d| format!(" ({d})"))
            .unwrap_or_default()
    );
    let _ = writeln!(s, "| Network | Label | Public |\n|---|---|---|");
    for e in r["scope"]["entries"].as_array().into_iter().flatten() {
        let _ = writeln!(
            s,
            "| {} | {} | {} |",
            cell(&e["net"]),
            cell(&e["label"]),
            cell(&e["public"])
        );
    }
    let _ = writeln!(s, "\n## Availability\n");
    let _ = writeln!(s, "| Target | Address | Checks | Available | Down periods | Avg RTT | Min RTT | Max RTT | Last 24 h | Last 7 days |\n|---|---|---|---|---|---|---|---|---|---|");
    for t in r["targets"].as_array().into_iter().flatten() {
        let _ = writeln!(
            s,
            "| {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |",
            cell(&t["name"]),
            cell(&t["address"]),
            cell(&t["range"]["checks"]),
            pct(&t["range"]["pct"]),
            cell(&t["down_periods"]),
            msv(&t["range"]["avg_rtt_ms"]),
            msv(&t["rtt_min_ms"]),
            msv(&t["rtt_max_ms"]),
            pct(&t["day"]["pct"]),
            pct(&t["week"]["pct"])
        );
    }
    if r["targets"].as_array().is_none_or(|a| a.is_empty()) {
        let _ = writeln!(s, "\nNo targets.");
    }
    let _ = writeln!(s, "\n## Interfaces\n");
    let _ = writeln!(
        s,
        "| Name | State | MAC | IPv4 | IPv6 | Gateway | MTU |\n|---|---|---|---|---|---|---|"
    );
    for i in r["interfaces"].as_array().into_iter().flatten() {
        let addrs = |k: &str| {
            i[k].as_array()
                .map(|a| {
                    a.iter()
                        .map(|x| format!("{}/{}", cell(&x["ip"]), cell(&x["prefix"])))
                        .collect::<Vec<_>>()
                        .join(", ")
                })
                .unwrap_or_default()
        };
        let gw = i["gateway"]
            .as_array()
            .map(|a| a.iter().map(cell).collect::<Vec<_>>().join(", "))
            .unwrap_or_default();
        let _ = writeln!(
            s,
            "| {} | {} | {} | {} | {} | {} | {} |",
            cell(&i["name"]),
            cell(&i["state"]),
            cell(&i["mac"]),
            addrs("ipv4"),
            addrs("ipv6"),
            gw,
            cell(&i["mtu"])
        );
    }
    let _ = writeln!(
        s,
        "\n## Routes\n\nSource: {}\n",
        cell(&r["routes"]["source"])
    );
    let _ = writeln!(
        s,
        "| Destination | Gateway | Interface | Metric |\n|---|---|---|---|"
    );
    for x in r["routes"]["items"].as_array().into_iter().flatten() {
        let _ = writeln!(
            s,
            "| {} | {} | {} | {} |",
            cell(&x["destination"]),
            cell(&x["gateway"]),
            cell(&x["interface"]),
            cell(&x["metric"])
        );
    }
    let _ = writeln!(
        s,
        "\nDNS resolvers ({}): {}",
        cell(&r["resolvers"]["source"]),
        r["resolvers"]["items"]
            .as_array()
            .map(|a| a.iter().map(cell).collect::<Vec<_>>().join(", "))
            .filter(|x| !x.is_empty())
            .unwrap_or_else(|| "none found".into())
    );
    s.push_str(&netlog::markdown(&r["internet_log"]));
    for (k, title) in [
        ("connection", "Connection checks"),
        ("traces", "Route traces"),
        ("latency", "Latency tests"),
        ("dns", "DNS queries"),
        ("bandwidth", "Bandwidth tests"),
        ("snmp", "SNMP reads"),
    ] {
        let _ = writeln!(s, "\n## {title}\n");
        let items = r[k].as_array().cloned().unwrap_or_default();
        if items.is_empty() {
            let _ = writeln!(s, "None in this period.");
            continue;
        }
        let _ = writeln!(s, "| Time (UTC) | Target | Result |\n|---|---|---|");
        for x in items {
            let _ = writeln!(
                s,
                "| {} | {} | {} |",
                cell(&x["time"]),
                cell(&x["target"]),
                cell(&x["summary"])
            );
        }
    }
    let _ = writeln!(
        s,
        "\n## Notes\n\n- The topology is inferred from interfaces, routes, the neighbour table and route traces; it is not a verified map ({} nodes, {} edges).\n- Only addresses inside the confirmed scope were probed. Values shown as \"–\" or \"no data\" were not measured.\n- Probes sent by this OpenNet process since it started: {}.",
        cell(&r["topology"]["nodes"]), cell(&r["topology"]["edges"]), cell(&r["probes_issued_this_session"])
    );
    s
}

#[derive(Debug, Clone, Serialize)]
pub struct Exported {
    pub markdown: String,
    pub json: String,
}

pub(crate) fn create_new(dir: &Path, base: &str, ext: &str, bytes: &[u8]) -> Result<PathBuf> {
    for i in 0..100 {
        let name = if i == 0 {
            format!("{base}.{ext}")
        } else {
            format!("{base}-{i}.{ext}")
        };
        let p = dir.join(name);
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&p)
        {
            Ok(mut f) => {
                f.write_all(bytes).map_err(|e| Error::io(&p, &e))?;
                f.sync_all().map_err(|e| Error::io(&p, &e))?;
                return Ok(p);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(Error::io(&p, &e)),
        }
    }
    Err(Error::new("io", "too many report files with the same name")
        .with("path", dir.display().to_string()))
}

pub(crate) fn check_dir(dir: &Path) -> Result<()> {
    if !dir.is_absolute() {
        return Err(Error::new(
            "not_absolute",
            format!("{} is not an absolute path", dir.display()),
        )
        .with("path", dir.display().to_string()));
    }
    if !dir.is_dir() {
        return Err(
            Error::new("not_a_folder", format!("{} is not a folder", dir.display()))
                .with("path", dir.display().to_string()),
        );
    }
    Ok(())
}

pub fn export(h: &Host, dir: &Path, range: &str) -> Result<Exported> {
    check_dir(dir)?;
    let r = build(h, range)?;
    let base = format!(
        "opennet-report-{}",
        stamp(r["generated_ms"].as_i64().unwrap_or(0))
    );
    let md = create_new(dir, &base, "md", markdown(&r).as_bytes())?;
    let js = create_new(
        dir,
        &base,
        "json",
        serde_json::to_string_pretty(&r)
            .unwrap_or_default()
            .as_bytes(),
    )?;
    Ok(Exported {
        markdown: md.display().to_string(),
        json: js.display().to_string(),
    })
}
