use serde::{Deserialize, Serialize};
#[cfg(target_os = "linux")]
use std::path::Path;
use std::time::Duration;
use sysinfo::{CpuRefreshKind, RefreshKind, System};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PowerSource {
    Mains,
    Battery,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Facts {
    #[serde(default)]
    pub power_source: Option<PowerSource>,
    #[serde(default)]
    pub power_plan: Option<String>,
    #[serde(default)]
    pub cpu_load_percent: Option<f32>,
}

const LOAD_WINDOW: Duration = Duration::from_millis(500);

fn cpu_load() -> Option<f32> {
    let kind = CpuRefreshKind::nothing().with_cpu_usage();
    let mut sys = System::new_with_specifics(RefreshKind::nothing().with_cpu(kind));
    std::thread::sleep(LOAD_WINDOW.max(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL));
    sys.refresh_cpu_usage();
    let v = sys.global_cpu_usage();
    (!sys.cpus().is_empty() && v.is_finite()).then(|| v.clamp(0.0, 100.0))
}

pub fn record() -> Facts {
    let (power_source, power_plan) = power();
    Facts {
        power_source,
        power_plan,
        cpu_load_percent: cpu_load(),
    }
}

#[cfg(target_os = "linux")]
fn power() -> (Option<PowerSource>, Option<String>) {
    (
        linux_source(Path::new("/sys/class/power_supply")),
        linux_plan(Path::new("/sys")),
    )
}

#[cfg(target_os = "linux")]
fn small(p: &Path) -> Option<String> {
    use std::io::Read;
    let mut s = String::new();
    std::fs::File::open(p)
        .ok()?
        .take(64)
        .read_to_string(&mut s)
        .ok()?;
    let s = s.trim();
    let ok = !s.is_empty() && s.chars().all(|c| c.is_ascii_graphic() || c == ' ');
    ok.then(|| s.to_string())
}

#[cfg(target_os = "linux")]
fn linux_source(dir: &Path) -> Option<PowerSource> {
    let mut battery = None;
    for e in std::fs::read_dir(dir).ok()?.flatten().take(64) {
        let p = e.path();
        if small(&p.join("scope")).as_deref() == Some("Device") {
            continue;
        }
        match small(&p.join("type")).as_deref() {
            Some("Battery") => match small(&p.join("status")).as_deref() {
                Some("Discharging") => battery = Some(PowerSource::Battery),
                Some("Charging" | "Full" | "Not charging") => {
                    battery = battery.or(Some(PowerSource::Mains))
                }
                _ => {}
            },
            Some("Mains" | "USB") if small(&p.join("online")).as_deref() == Some("1") => {
                return Some(PowerSource::Mains);
            }
            _ => {}
        }
    }
    battery
}

#[cfg(target_os = "linux")]
fn linux_plan(sys: &Path) -> Option<String> {
    let profile = small(&sys.join("firmware/acpi/platform_profile"));
    let governor = small(&sys.join("devices/system/cpu/cpu0/cpufreq/scaling_governor"));
    match (profile, governor) {
        (Some(p), Some(g)) => Some(format!("{p} · {g}")),
        (p, g) => p.or(g),
    }
}

#[cfg(windows)]
fn power() -> (Option<PowerSource>, Option<String>) {
    (win::source(), win::plan())
}

#[cfg(windows)]
mod win {
    use super::PowerSource;
    use std::ffi::c_void;

    #[repr(C)]
    #[derive(Default)]
    struct SystemPowerStatus {
        ac_line: u8,
        battery_flag: u8,
        battery_percent: u8,
        system_flag: u8,
        battery_seconds: u32,
        battery_full_seconds: u32,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Guid {
        a: u32,
        b: u16,
        c: u16,
        d: [u8; 8],
    }

    #[link(name = "kernel32", kind = "raw-dylib")]
    extern "system" {
        fn GetSystemPowerStatus(out: *mut SystemPowerStatus) -> i32;
        fn LocalFree(mem: *mut c_void) -> *mut c_void;
    }

    #[link(name = "powrprof", kind = "raw-dylib")]
    extern "system" {
        fn PowerGetActiveScheme(root: *mut c_void, out: *mut *mut Guid) -> u32;
    }

    pub fn source() -> Option<PowerSource> {
        let mut s = SystemPowerStatus::default();
        if unsafe { GetSystemPowerStatus(&mut s) } == 0 {
            return None;
        }
        match s.ac_line {
            0 => Some(PowerSource::Battery),
            1 => Some(PowerSource::Mains),
            _ => None,
        }
    }

    pub fn plan() -> Option<String> {
        let mut p: *mut Guid = std::ptr::null_mut();
        let g = unsafe {
            if PowerGetActiveScheme(std::ptr::null_mut(), &mut p) != 0 || p.is_null() {
                return None;
            }
            let g = *p;
            LocalFree(p.cast());
            g
        };
        let d: String = g.d.iter().map(|b| format!("{b:02x}")).collect();
        let id = format!(
            "{:08x}-{:04x}-{:04x}-{}-{}",
            g.a,
            g.b,
            g.c,
            &d[..4],
            &d[4..]
        );
        Some(super::plan_name(&id))
    }
}

#[cfg(any(windows, test))]
fn plan_name(guid: &str) -> String {
    match guid {
        "381b4222-f694-41f0-9685-ff5bb260df2e" => "balanced",
        "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c" => "high-performance",
        "a1841308-3541-4fab-bc81-f71556f20b4a" => "power-saver",
        "e9a42b02-d5df-448d-aa00-03f14749eb61" => "ultimate-performance",
        other => other,
    }
    .into()
}

#[cfg(not(any(windows, target_os = "linux")))]
fn power() -> (Option<PowerSource>, Option<String>) {
    (None, None)
}

#[cfg(test)]
mod t {
    use super::*;

    #[test]
    fn records_a_load_value_and_old_facts_parse() {
        let f = record();
        assert!(f
            .cpu_load_percent
            .is_none_or(|l| (0.0..=100.0).contains(&l)));
        assert_eq!(
            serde_json::from_str::<Facts>("{}").unwrap(),
            Facts::default()
        );
        assert_eq!(
            plan_name("a1841308-3541-4fab-bc81-f71556f20b4a"),
            "power-saver"
        );
        assert_eq!(plan_name("x"), "x");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_power_files() {
        let d = tempfile::tempdir().unwrap();
        let put = |p: &str, v: &str| {
            let p = d.path().join(p);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, v).unwrap();
        };
        assert_eq!(linux_source(&d.path().join("ps")), None);
        put("ps/mouse/type", "Battery\n");
        put("ps/mouse/scope", "Device\n");
        put("ps/mouse/status", "Discharging\n");
        assert_eq!(linux_source(&d.path().join("ps")), None);
        put("ps/AC/type", "Mains\n");
        put("ps/AC/online", "0\n");
        put("ps/BAT0/type", "Battery\n");
        put("ps/BAT0/status", "Discharging\n");
        assert_eq!(
            linux_source(&d.path().join("ps")),
            Some(PowerSource::Battery)
        );
        put("ps/AC/online", "1\n");
        assert_eq!(linux_source(&d.path().join("ps")), Some(PowerSource::Mains));
        assert_eq!(linux_plan(d.path()), None);
        put("firmware/acpi/platform_profile", "low-power\n");
        assert_eq!(linux_plan(d.path()).as_deref(), Some("low-power"));
        put(
            "devices/system/cpu/cpu0/cpufreq/scaling_governor",
            "powersave\n",
        );
        assert_eq!(
            linux_plan(d.path()).as_deref(),
            Some("low-power · powersave")
        );
    }
}
