use crate::run::RunResult;
use crate::stamp;

fn q(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

fn num(x: Option<f64>) -> String {
    x.filter(|v| v.is_finite())
        .map(|v| format!("{v:.6}"))
        .unwrap_or_default()
}

pub const CSV_HEADER: &str = "run_id,started_utc,label,outcome,methodology_version,app_version,build,target,cpu_model,physical_cores,logical_threads,ram_bytes,os,profile,repetitions,warmup,test,category,status,unit,higher_is_better,threads,n,mean,min,max,median,stdev,cv_percent,samples,durations_s,io_mode,io_method,p50_us,p95_us,p99_us,mb_s_mean,temp_start_c,temp_max_c,temp_note,work,error";

pub fn csv(runs: &[RunResult]) -> String {
    let mut out = String::from(CSV_HEADER);
    out.push('\n');
    for r in runs {
        for t in &r.tests {
            let st = t.stats.as_ref();
            let samples: Vec<String> = t
                .samples
                .iter()
                .map(|s| format!("{:.6}", s.value))
                .collect();
            let secs: Vec<String> = t
                .samples
                .iter()
                .map(|s| format!("{:.6}", s.seconds))
                .collect();
            let mbs: Vec<f64> = t.samples.iter().filter_map(|s| s.mb_s).collect();
            let row = [
                q(&r.id),
                q(&stamp(r.started)),
                q(r.label.as_deref().unwrap_or("")),
                q(&format!("{:?}", r.outcome).to_lowercase()),
                q(&r.methodology_version),
                q(&r.app_version),
                q(&r.build),
                q(&r.target),
                q(&r.system.cpu_model),
                r.system
                    .physical_cores
                    .map(|c| c.to_string())
                    .unwrap_or_default(),
                r.system.logical_threads.to_string(),
                r.system.ram_total.to_string(),
                q(&format!("{} {}", r.system.os_name, r.system.os_version)),
                q(&format!("{:?}", r.config.profile).to_lowercase()),
                r.config.repetitions.to_string(),
                r.config.warmup.to_string(),
                q(&t.id.id()),
                q(&format!("{:?}", t.category).to_lowercase()),
                q(&serde_json::to_value(t.status)
                    .ok()
                    .and_then(|v| v.as_str().map(String::from))
                    .unwrap_or_default()),
                q(&t.unit),
                t.higher_is_better.to_string(),
                t.threads.to_string(),
                st.map(|s| s.n.to_string()).unwrap_or_default(),
                num(st.map(|s| s.mean)),
                num(st.map(|s| s.min)),
                num(st.map(|s| s.max)),
                num(st.map(|s| s.median)),
                num(st.map(|s| s.stdev)),
                num(st.map(|s| s.cv_percent)),
                q(&samples.join(";")),
                q(&secs.join(";")),
                t.io.as_ref()
                    .map(|i| format!("{:?}", i.mode).to_lowercase())
                    .unwrap_or_default(),
                q(t.io.as_ref().map(|i| i.method.as_str()).unwrap_or("")),
                num(t.latency.as_ref().map(|l| l.p50_us)),
                num(t.latency.as_ref().map(|l| l.p95_us)),
                num(t.latency.as_ref().map(|l| l.p99_us)),
                num((!mbs.is_empty()).then(|| mbs.iter().sum::<f64>() / mbs.len() as f64)),
                num(r.thermal.start_c.map(|c| c as f64)),
                num(r.thermal.max_c.map(|c| c as f64)),
                q(r.thermal.note.as_deref().unwrap_or("")),
                q(&t.work),
                q(t.error.as_deref().unwrap_or("")),
            ];
            out.push_str(&row.join(","));
            out.push('\n');
        }
    }
    out
}

pub fn json(runs: &[RunResult]) -> String {
    match runs {
        [one] => serde_json::to_string_pretty(one),
        many => serde_json::to_string_pretty(many),
    }
    .unwrap_or_default()
}

pub fn filename(runs: &[RunResult], format: &str) -> String {
    match runs {
        [one] => format!("openbench-{}.{format}", one.id),
        _ => format!("openbench-{}-runs.{format}", runs.len()),
    }
}

#[cfg(test)]
mod t {
    use super::*;

    #[test]
    fn quoting() {
        assert_eq!(q("a,b"), "\"a,b\"");
        assert_eq!(q("say \"hi\""), "\"say \"\"hi\"\"\"");
        assert_eq!(q("plain"), "plain");
        assert_eq!(num(Some(f64::NAN)), "");
        assert_eq!(num(Some(1.5)), "1.500000");
    }
}
