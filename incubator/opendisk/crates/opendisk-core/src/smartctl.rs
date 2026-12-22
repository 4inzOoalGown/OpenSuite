use crate::{fail, parse, Avail, Fail, Health, ReportedStatus, SmartAttribute, TempSensor};
use serde_json::Value;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub const ORIGIN: &str = "smartctl";
pub const ARGS: &[&str] = &["--json=c", "--all", "--nocheck=standby"];
pub const TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Debug, Clone, PartialEq, Default)]
pub struct NvmeData {
    pub critical_warning: Option<u8>,
    pub temperature_c: Option<f64>,
    pub available_spare: Option<u8>,
    pub available_spare_threshold: Option<u8>,
    pub percentage_used: Option<u8>,
    pub data_read_bytes: Option<u64>,
    pub data_written_bytes: Option<u64>,
    pub power_cycles: Option<u64>,
    pub power_on_hours: Option<u64>,
    pub unsafe_shutdowns: Option<u64>,
    pub media_errors: Option<u64>,
    pub error_log_entries: Option<u64>,
    pub warning_temp_minutes: Option<u64>,
    pub critical_temp_minutes: Option<u64>,
    pub sensors: Vec<f64>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ScsiErrors {
    pub read_corrected: Option<u64>,
    pub read_uncorrected: Option<u64>,
    pub write_corrected: Option<u64>,
    pub write_uncorrected: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Report {
    pub version: Option<String>,
    pub exit_status: u64,
    pub messages: Vec<String>,
    pub protocol: Option<String>,
    pub model: Option<String>,
    pub serial: Option<String>,
    pub firmware: Option<String>,
    pub capacity: Option<u64>,
    pub rotation_rate: Option<u64>,
    pub passed: Option<bool>,
    pub temperature_c: Option<f64>,
    pub power_on_hours: Option<u64>,
    pub power_cycles: Option<u64>,
    pub nvme: Option<NvmeData>,
    pub ata: Option<Vec<SmartAttribute>>,
    pub ata_logged_errors: Option<u64>,
    pub scsi: Option<ScsiErrors>,
}

impl Report {
    pub fn summary(&self) -> String {
        let v = format!(
            "smartctl {}",
            self.version.as_deref().unwrap_or("(version not reported)")
        );
        match &self.protocol {
            Some(p) => format!("{v} · {p}"),
            None => v,
        }
    }
}

fn u(v: &Value) -> Option<u64> {
    v.as_u64()
}
fn u8v(v: &Value) -> Option<u8> {
    v.as_u64().and_then(|n| u8::try_from(n).ok())
}
fn s(v: &Value) -> Option<String> {
    v.as_str()
        .map(|x| x.trim().to_string())
        .filter(|x| !x.is_empty())
}

fn nvme(v: &Value) -> Option<NvmeData> {
    let l = v.get("nvme_smart_health_information_log")?;
    if !l.is_object() {
        return None;
    }
    let units = |k: &str| u(&l[k]).map(|n| n.saturating_mul(512_000));
    Some(NvmeData {
        critical_warning: u8v(&l["critical_warning"]),
        temperature_c: l["temperature"].as_f64(),
        available_spare: u8v(&l["available_spare"]).filter(|&p| p <= 100),
        available_spare_threshold: u8v(&l["available_spare_threshold"]).filter(|&p| p <= 100),
        percentage_used: u8v(&l["percentage_used"]),
        data_read_bytes: units("data_units_read"),
        data_written_bytes: units("data_units_written"),
        power_cycles: u(&l["power_cycles"]),
        power_on_hours: u(&l["power_on_hours"]),
        unsafe_shutdowns: u(&l["unsafe_shutdowns"]),
        media_errors: u(&l["media_errors"]),
        error_log_entries: u(&l["num_err_log_entries"]),
        warning_temp_minutes: u(&l["warning_temp_time"]),
        critical_temp_minutes: u(&l["critical_comp_time"]),
        sensors: l["temperature_sensors"]
            .as_array()
            .map(|a| a.iter().filter_map(Value::as_f64).collect())
            .unwrap_or_default(),
    })
}

fn ata(v: &Value) -> Option<Vec<SmartAttribute>> {
    let t = v.get("ata_smart_attributes")?.get("table")?.as_array()?;
    let out: Vec<SmartAttribute> = t
        .iter()
        .filter_map(|a| {
            let id = u8v(&a["id"])?;
            let known = parse::smart_name(id);
            let name = match (known, s(&a["name"])) {
                ("Vendor specific", Some(n)) => n.replace('_', " "),
                (k, _) => k.to_string(),
            };
            let flags = a["flags"]["value"].as_u64().unwrap_or(0) as u16;
            Some(SmartAttribute {
                id,
                name,
                flags,
                prefailure: a["flags"]["prefailure"].as_bool().unwrap_or(flags & 1 == 1),
                current: u8v(&a["value"])?,
                worst: u8v(&a["worst"])?,
                threshold: match u8v(&a["thresh"]) {
                    Some(t) => Avail::ok(t),
                    None => Avail::coded("not_reported", "smartctl reported no threshold"),
                },
                raw: u(&a["raw"]["value"])?,
            })
        })
        .collect();
    (!out.is_empty()).then_some(out)
}

fn scsi(v: &Value) -> Option<ScsiErrors> {
    let l = v.get("scsi_error_counter_log")?;
    let side = |k: &str| {
        let x = &l[k];
        (
            u(&x["total_errors_corrected"]),
            u(&x["total_uncorrected_errors"]),
        )
    };
    let (rc, ru) = side("read");
    let (wc, wu) = side("write");
    if [rc, ru, wc, wu].iter().all(Option::is_none) {
        return None;
    }
    Some(ScsiErrors {
        read_corrected: rc,
        read_uncorrected: ru,
        write_corrected: wc,
        write_uncorrected: wu,
    })
}

pub fn parse(json: &[u8]) -> Result<Report, Fail> {
    let v: Value = serde_json::from_slice(json)
        .map_err(|e| fail("invalid_data", format!("smartctl output is not JSON: {e}")))?;
    let sc = &v["smartctl"];
    if !sc.is_object() {
        return Err(fail(
            "invalid_data",
            "smartctl output has no \"smartctl\" section",
        ));
    }
    let exit_status = sc["exit_status"].as_u64().unwrap_or(0);
    let messages: Vec<String> = sc["messages"]
        .as_array()
        .map(|a| a.iter().filter_map(|m| s(&m["string"])).collect())
        .unwrap_or_default();
    let joined = messages.join("; ");
    let low = joined.to_lowercase();
    if low.contains("permission denied") || low.contains("operation not permitted") {
        return Err(fail(
            "needs_admin",
            format!(
                "smartctl could not open the device ({joined}); this needs administrator rights"
            ),
        ));
    }
    if low.contains("standby mode") || low.contains("sleep mode") {
        return Err(fail(
            "standby",
            format!("the drive is in standby or sleep mode and was not woken up ({joined})"),
        ));
    }
    if low.contains("unable to detect device type") || low.contains("unknown usb bridge") {
        return Err(fail(
            "unsupported",
            format!("smartctl does not support this device ({joined})"),
        ));
    }
    if exit_status & 1 != 0 {
        return Err(fail(
            "os_error",
            format!("smartctl rejected the command line ({joined})"),
        ));
    }
    let version = sc["version"].as_array().map(|a| {
        a.iter()
            .filter_map(Value::as_u64)
            .map(|n| n.to_string())
            .collect::<Vec<_>>()
            .join(".")
    });
    let r = Report {
        version,
        exit_status,
        protocol: s(&v["device"]["protocol"]),
        model: s(&v["model_name"]),
        serial: s(&v["serial_number"]),
        firmware: s(&v["firmware_version"]),
        capacity: u(&v["user_capacity"]["bytes"]),
        rotation_rate: u(&v["rotation_rate"]),
        passed: v["smart_status"]["passed"].as_bool(),
        temperature_c: v["temperature"]["current"].as_f64(),
        power_on_hours: u(&v["power_on_time"]["hours"]),
        power_cycles: u(&v["power_cycle_count"]),
        nvme: nvme(&v),
        ata: ata(&v),
        ata_logged_errors: u(&v["ata_smart_error_log"]["extended"]["count"])
            .or_else(|| u(&v["ata_smart_error_log"]["summary"]["count"])),
        scsi: scsi(&v),
        messages,
    };
    let has_data = r.passed.is_some()
        || r.nvme.is_some()
        || r.ata.is_some()
        || r.scsi.is_some()
        || r.temperature_c.is_some()
        || r.power_on_hours.is_some();
    if !has_data {
        let detail = if joined.is_empty() {
            format!("exit status {exit_status}")
        } else {
            joined
        };
        let code = if low.contains("unsupported") || low.contains("not supported") {
            "unsupported"
        } else if exit_status & 2 != 0 {
            "os_error"
        } else {
            "not_reported"
        };
        return Err(fail(
            code,
            format!("smartctl returned no health data ({detail})"),
        ));
    }
    Ok(r)
}

fn exe() -> &'static str {
    if cfg!(windows) {
        "smartctl.exe"
    } else {
        "smartctl"
    }
}

pub fn locate() -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    dirs.extend(["/usr/sbin", "/usr/local/sbin", "/sbin"].map(PathBuf::from));
    dirs.into_iter()
        .filter(|d| d.is_absolute())
        .map(|d| d.join(exe()))
        .find(|p| p.is_file())
}

pub fn command_line(device: &str) -> String {
    format!("smartctl {} {device}", ARGS.join(" "))
}

pub fn run(program: &Path, device: &str, timeout: Duration) -> Result<Vec<u8>, Fail> {
    let mut child = Command::new(program)
        .args(ARGS)
        .arg(device)
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| fail("os_error", format!("smartctl could not be started: {e}")))?;
    let mut out = child
        .stdout
        .take()
        .ok_or_else(|| fail("os_error", "no output pipe"))?;
    let reader = std::thread::spawn(move || {
        let mut b = vec![];
        let _ = out.read_to_end(&mut b);
        b
    });
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(20)),
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(fail(
                    "timeout",
                    format!("smartctl did not answer within {} s", timeout.as_secs()),
                ));
            }
            Err(e) => return Err(fail("os_error", format!("smartctl: {e}"))),
        }
    }
    let b = reader.join().unwrap_or_default();
    if b.is_empty() {
        return Err(fail("os_error", "smartctl printed nothing"));
    }
    Ok(b)
}

pub fn not_installed() -> Fail {
    fail(
        "not_installed",
        "smartctl is not installed; without it the drive's own health data needs root rights",
    )
}

pub fn read(program: Option<&Path>, device: &str) -> Result<Report, Fail> {
    let p = program.ok_or_else(not_installed)?;
    parse(&run(p, device, TIMEOUT)?)
}

pub fn apply(h: &mut Health, r: &Report) {
    const O: &str = ORIGIN;
    if let Some(p) = r.passed {
        if !h.reported_status.is_available() {
            h.reported_status = Avail::ok(ReportedStatus {
                status: if p { "passed" } else { "failed" }.into(),
                detail: None,
                origin: O.into(),
            });
            h.origins.insert("reported_status".into(), O.into());
        }
    }
    let n = r.nvme.clone().unwrap_or_default();
    h.set(
        "temperature_c",
        O,
        |h| &mut h.temperature_c,
        r.temperature_c.or(n.temperature_c),
    );
    h.set(
        "power_on_hours",
        O,
        |h| &mut h.power_on_hours,
        r.power_on_hours.or(n.power_on_hours),
    );
    h.set(
        "power_cycles",
        O,
        |h| &mut h.power_cycles,
        r.power_cycles.or(n.power_cycles),
    );
    if r.nvme.is_some() {
        h.set(
            "wear_percent",
            O,
            |h| &mut h.wear_percent,
            n.percentage_used,
        );
        h.set(
            "nvme",
            O,
            |h| &mut h.nvme.critical_warning,
            n.critical_warning,
        );
        h.set(
            "nvme",
            O,
            |h| &mut h.nvme.warning_temp_minutes,
            n.warning_temp_minutes,
        );
        h.set(
            "nvme",
            O,
            |h| &mut h.nvme.critical_temp_minutes,
            n.critical_temp_minutes,
        );
        h.set(
            "nvme",
            O,
            |h| &mut h.nvme.available_spare,
            n.available_spare,
        );
        h.set(
            "nvme",
            O,
            |h| &mut h.nvme.available_spare_threshold,
            n.available_spare_threshold,
        );
        h.set(
            "nvme",
            O,
            |h| &mut h.nvme.percentage_used,
            n.percentage_used,
        );
        h.set("nvme", O, |h| &mut h.nvme.media_errors, n.media_errors);
        h.set(
            "nvme",
            O,
            |h| &mut h.nvme.data_read_bytes,
            n.data_read_bytes,
        );
        h.set(
            "nvme",
            O,
            |h| &mut h.nvme.data_written_bytes,
            n.data_written_bytes,
        );
        h.set(
            "nvme",
            O,
            |h| &mut h.nvme.unsafe_shutdowns,
            n.unsafe_shutdowns,
        );
        h.set(
            "nvme",
            O,
            |h| &mut h.nvme.error_log_entries,
            n.error_log_entries,
        );
        for (i, c) in n.sensors.iter().enumerate() {
            h.sensors.push(TempSensor {
                label: format!("NVMe temperature sensor {}", i + 1),
                current_c: *c,
                origin: O.into(),
                location: "smartctl nvme_smart_health_information_log".into(),
            });
        }
    }
    if let Some(a) = &r.ata {
        h.set("smart", O, |h| &mut h.smart, Some(a.clone()));
        let attrs = a.as_slice();
        h.set(
            "power_on_hours",
            O,
            |h| &mut h.power_on_hours,
            parse::ata_power_on_hours(attrs),
        );
        h.set(
            "power_cycles",
            O,
            |h| &mut h.power_cycles,
            parse::ata_power_cycles(attrs),
        );
        h.set(
            "temperature_c",
            O,
            |h| &mut h.temperature_c,
            parse::ata_temperature(attrs),
        );
    }
    h.set(
        "errors.logged_errors",
        O,
        |h| &mut h.errors.logged_errors,
        r.ata_logged_errors,
    );
    if let Some(e) = &r.scsi {
        h.set(
            "errors.read_corrected",
            O,
            |h| &mut h.errors.read_corrected,
            e.read_corrected,
        );
        h.set(
            "errors.read_uncorrected",
            O,
            |h| &mut h.errors.read_uncorrected,
            e.read_uncorrected,
        );
        h.set(
            "errors.write_corrected",
            O,
            |h| &mut h.errors.write_corrected,
            e.write_corrected,
        );
        h.set(
            "errors.write_uncorrected",
            O,
            |h| &mut h.errors.write_uncorrected,
            e.write_uncorrected,
        );
    }
}
