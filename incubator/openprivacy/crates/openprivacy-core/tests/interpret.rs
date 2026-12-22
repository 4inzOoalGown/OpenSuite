use openprivacy_core::model::{EntryState, Item, Origin, ReadStatus, State};
use openprivacy_core::reg::{filetime_to_unix, Fixture, RegValue};
use openprivacy_core::text::{Lang, Tx};
use openprivacy_core::{change, export, from_fixture, windows, EXAMPLE_FIXTURE};

fn example(lang: Lang) -> Vec<Item> {
    from_fixture(EXAMPLE_FIXTURE, lang).unwrap().items
}

fn get<'a>(items: &'a [Item], id: &str) -> &'a Item {
    items.iter().find(|i| i.id == id).unwrap()
}

fn fixture(keys: &str) -> Fixture {
    Fixture::parse(&format!(
        r#"{{ "description": "fixture: inline test data", "keys": {{ {keys} }} }}"#
    ))
    .unwrap()
}

const EN: Tx = Tx(Lang::En);

#[test]
fn fixture_example_is_labelled_and_complete() {
    let inv = from_fixture(EXAMPLE_FIXTURE, Lang::En).unwrap();
    assert_eq!(inv.origin, Origin::Fixture);
    assert!(inv.fixture.as_deref().unwrap().contains("synthetic"));
    assert!(inv
        .read_only
        .contains("never touches antivirus, firewall, Windows Update"));
    let ids: Vec<&str> = inv.items.iter().map(|i| i.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "telemetry",
            "diagtrack",
            "advertising",
            "tailored",
            "location",
            "webcam",
            "microphone",
            "activity",
            "startup",
            "tasks",
            "browser",
            "language_list",
            "app_launches",
            "online_speech",
            "start_recommendations"
        ]
    );
    for it in &inv.items {
        assert!(!it.meaning.is_empty() && !it.change.is_empty(), "{}", it.id);
        assert!(!it.sources.is_empty(), "{}", it.id);
        assert!(!it.title.contains('.'), "untranslated title {}", it.title);
    }
}

#[test]
fn telemetry_policy_wins_over_setting() {
    let items = example(Lang::En);
    let t = get(&items, "telemetry");
    assert_eq!(t.state, State::Limited);
    assert_eq!(t.value, "Required (1), set by policy");
    assert_eq!(
        t.note.as_deref(),
        Some("The maximum allowed level (MaxTelemetryAllowed) is Optional (3).")
    );
    assert_eq!(
        t.sources[0].raw.as_deref(),
        Some("1 (REG_DWORD 0x00000001)")
    );
    assert_eq!(t.sources[0].location, windows::DATACOLL_POLICY);

    let f = fixture(&format!(
        r#""{}": {{ "AllowTelemetry": {{ "dword": 3 }} }}"#,
        windows::DATACOLL_SETTING.replace('\\', "\\\\")
    ));
    let t = windows::telemetry(&f, &EN);
    assert_eq!(
        (t.state, t.value.as_str()),
        (State::On, "Optional (3), set in Settings")
    );
    assert_eq!(t.sources[0].status, ReadStatus::Missing);

    let t = windows::telemetry(&fixture(""), &EN);
    assert_eq!(t.state, State::NotSet);
    assert!(t.value.starts_with("Not set"));

    let f = fixture(&format!(
        r#""{}": {{ "AllowTelemetry": {{ "dword": 9 }} }}"#,
        windows::DATACOLL_POLICY.replace('\\', "\\\\")
    ));
    assert_eq!(
        windows::telemetry(&f, &EN).value,
        "Unknown value 9, set by policy"
    );
}

#[test]
fn diagtrack_start_types() {
    for (start, delayed, state, value) in [
        (2, 0, State::On, "Automatic (2)"),
        (2, 1, State::On, "Automatic, delayed start (2)"),
        (3, 0, State::On, "Manual (3)"),
        (4, 0, State::Off, "Disabled (4)"),
    ] {
        let f = fixture(&format!(
            r#""{}": {{ "Start": {{ "dword": {start} }}, "DelayedAutostart": {{ "dword": {delayed} }} }}"#,
            windows::DIAGTRACK.replace('\\', "\\\\")
        ));
        let d = windows::diagtrack(&f, &EN);
        assert_eq!((d.state, d.value.as_str()), (state, value));
    }
    let d = windows::diagtrack(&fixture(""), &EN);
    assert_eq!(d.value, "Service not installed");
}

#[test]
fn advertising_and_tailored() {
    let items = example(Lang::En);
    assert_eq!(get(&items, "advertising").state, State::On);
    assert_eq!(get(&items, "tailored").state, State::Off);
    let f = fixture(&format!(
        r#""{}": {{ "Enabled": {{ "dword": 1 }} }}, "{}": {{ "DisabledByGroupPolicy": {{ "dword": 1 }} }}"#,
        windows::ADV_USER.replace('\\', "\\\\"),
        windows::ADV_POLICY.replace('\\', "\\\\")
    ));
    let a = windows::advertising(&f, &EN);
    assert_eq!(
        (a.state, a.value.as_str()),
        (State::Off, "Off, turned off by policy")
    );
}

#[test]
fn per_user_preferences_with_policies() {
    let items = example(Lang::En);
    let l = get(&items, "language_list");
    assert_eq!(
        (l.state, l.value.as_str(), l.setting.as_deref()),
        (
            State::NotSet,
            "Not set (Windows default)",
            Some("language_list")
        )
    );
    assert_eq!(
        l.note.as_deref(),
        Some("Microsoft documents no Group Policy for this setting.")
    );
    assert_eq!(get(&items, "app_launches").state, State::On);
    assert_eq!(get(&items, "online_speech").state, State::On);
    assert!(get(&items, "telemetry").setting.is_none());
    let esc = |k: &str| k.replace('\\', "\\\\");
    let f = fixture(&format!(
        r#""{}": {{ "Start_TrackProgs": {{ "dword": 1 }} }}, "{}": {{ "NoInstrumentation": {{ "dword": 1 }} }}, "{}": {{ "HasAccepted": {{ "dword": 0 }} }}, "{}": {{ "AllowInputPersonalization": {{ "dword": 1 }} }}"#,
        esc(change::EXPLORER_ADV),
        esc(change::EXPLORER_POLICY),
        esc(change::SPEECH_USER),
        esc(change::SPEECH_POLICY)
    ));
    let items = windows::inventory(&f, &EN);
    let a = get(&items, "app_launches");
    assert_eq!(
        (a.state, a.value.as_str()),
        (State::Limited, "On, managed by your organisation")
    );
    assert!(a.note.as_deref().unwrap().contains(
        r"Managed by your organisation: HKCU\Software\Microsoft\Windows\CurrentVersion\Policies\Explorer\NoInstrumentation = 1"
    ));
    let sp = get(&items, "online_speech");
    assert_eq!((sp.state, sp.note.as_deref()), (State::Off, None));
    let f = Fixture::parse(&format!(
        r#"{{ "description": "d", "keys": {{}}, "denied": ["{}"] }}"#,
        esc(change::SPEECH_POLICY)
    ))
    .unwrap();
    let sp = windows::preference(
        &f,
        change::find(&change::catalog(), "online_speech").unwrap(),
        &EN,
    );
    assert!(sp.note.as_deref().unwrap().contains("could not be read"));
}

#[test]
fn app_permissions_from_consent_store() {
    let items = example(Lang::En);
    let loc = get(&items, "location");
    assert_eq!(loc.state, State::On);
    assert_eq!(loc.value, "On: 2 of 3 listed apps allowed");
    let photos = loc
        .entries
        .iter()
        .find(|e| e.name.ends_with("photos.exe"))
        .unwrap();
    assert_eq!(photos.name, r"C:\Program Files\Example Photos\photos.exe");
    assert_eq!(photos.state, EntryState::Listed);
    assert_eq!(photos.last_used, Some(1_796_134_800));
    let weather = loc
        .entries
        .iter()
        .find(|e| e.name.starts_with("Microsoft.BingWeather"))
        .unwrap();
    assert_eq!(weather.state, EntryState::Deny);

    let cam = get(&items, "webcam");
    let meet = cam
        .entries
        .iter()
        .find(|e| e.name.ends_with("meet.exe"))
        .unwrap();
    assert!(meet
        .detail
        .as_deref()
        .unwrap()
        .contains("No end time recorded"));
    assert!(cam
        .sources
        .iter()
        .any(|s| s.location.ends_with(r"webcam\NonPackaged")
            && s.raw.as_deref() == Some("\"Allow\" (REG_SZ)")));

    let mic = get(&items, "microphone");
    assert_eq!(
        (mic.state, mic.value.as_str()),
        (State::Off, "Off for this user")
    );

    let f = fixture(&format!(
        r#""{}\\location": {{ "Value": {{ "sz": "Deny" }} }}, "{}\\location": {{ "Value": {{ "sz": "Allow" }} }}"#,
        windows::CONSENT_HKLM.replace('\\', "\\\\"),
        windows::CONSENT_HKCU.replace('\\', "\\\\")
    ));
    assert_eq!(
        windows::permission(&f, "location", &EN).value,
        "Off for the whole device"
    );

    let f = fixture(&format!(
        r#""{}": {{ "LetAppsAccessCamera": {{ "dword": 2 }} }}, "{}\\webcam": {{ "Value": {{ "sz": "Allow" }} }}"#,
        windows::APP_PRIVACY.replace('\\', "\\\\"),
        windows::CONSENT_HKCU.replace('\\', "\\\\")
    ));
    let w = windows::permission(&f, "webcam", &EN);
    assert_eq!(
        (w.state, w.value.as_str()),
        (State::Off, "Always denied by policy")
    );
}

#[test]
fn activity_history_policies() {
    let items = example(Lang::En);
    let a = get(&items, "activity");
    assert_eq!(a.state, State::Off);
    assert_eq!(a.value, "Off by policy (PublishUserActivities)");
    let a = windows::activity(&fixture(""), &EN);
    assert_eq!(a.state, State::NotSet);
    assert!(a.note.as_deref().unwrap().contains("not read"));
}

#[test]
fn startup_entries_with_startup_approved() {
    let items = example(Lang::En);
    let s = get(&items, "startup");
    assert_eq!(s.value, "6 entries, 2 switched off");
    let st = |n: &str| s.entries.iter().find(|e| e.name == n).unwrap().state;
    assert_eq!(st("ExampleSync"), EntryState::Enabled);
    assert_eq!(st("ExampleChat"), EntryState::Disabled);
    assert_eq!(st("ExampleUpdater"), EntryState::Disabled);
    assert_eq!(st("SecurityHealth"), EntryState::Enabled);
    assert_eq!(st("Example Notes.lnk"), EntryState::Enabled);
    assert!(!s.entries.iter().any(|e| e.name == "desktop.ini"));
    let once = s
        .entries
        .iter()
        .find(|e| e.name == "ExampleSetupCleanup")
        .unwrap();
    assert!(once.detail.as_deref().unwrap().contains("Runs once"));
    assert_eq!(
        windows::approved_state(Some(&RegValue::Binary(vec![3, 0]))),
        EntryState::Disabled
    );
    assert_eq!(
        windows::approved_state(Some(&RegValue::Binary(vec![2, 0]))),
        EntryState::Enabled
    );
    assert_eq!(windows::approved_state(None), EntryState::Enabled);
}

#[test]
fn scheduled_tasks_summary() {
    let items = example(Lang::En);
    let t = get(&items, "tasks");
    assert_eq!(t.value, "6 tasks: 4 from Microsoft, 2 other");
    let names: Vec<&str> = t.entries.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(
        names,
        [
            r"\ExampleUpdaterTaskMachineCore",
            r"\ExampleVendor\Usage Upload"
        ]
    );
    assert_eq!(t.entries[1].value, "Disabled");
    assert_eq!(
        windows::parse_csv_line(r#""\A ""quoted"", b","N/A","Ready""#),
        [r#"\A "quoted", b"#, "N/A", "Ready"]
    );
    let f = Fixture::parse(
        r#"{ "description": "fixture", "tasks_error": "ERROR: Access is denied." }"#,
    )
    .unwrap();
    let t = windows::tasks(&f, &EN);
    assert_eq!(t.state, State::Unavailable);
    assert_eq!(
        t.sources[0].detail.as_deref(),
        Some("ERROR: Access is denied.")
    );
}

#[test]
fn default_browser_names() {
    let items = example(Lang::En);
    assert_eq!(get(&items, "browser").value, "Mozilla Firefox");
    assert_eq!(windows::browser_name("MSEdgeHTM"), Some("Microsoft Edge"));
    assert_eq!(windows::browser_name("ChromeHTML"), Some("Google Chrome"));
    assert_eq!(windows::browser_name("SomethingElse"), None);
    let f = fixture(&format!(
        r#""{}\\https\\UserChoice": {{ "ProgId": {{ "sz": "ChromeHTML" }} }}, "{}\\http\\UserChoice": {{ "ProgId": {{ "sz": "MSEdgeHTM" }} }}"#,
        windows::URL_ASSOC.replace('\\', "\\\\"),
        windows::URL_ASSOC.replace('\\', "\\\\")
    ));
    assert_eq!(
        windows::browser(&f, &EN).value,
        "http and https open different apps: Microsoft Edge / Google Chrome"
    );
    let f = fixture(&format!(
        r#""{}\\https\\UserChoice": {{ "ProgId": {{ "sz": "AcmeURL" }} }}, "HKCR\\AcmeURL\\Application": {{ "ApplicationName": {{ "sz": "Acme Browser" }} }}"#,
        windows::URL_ASSOC.replace('\\', "\\\\")
    ));
    assert_eq!(windows::browser(&f, &EN).value, "Acme Browser");
}

#[test]
fn denied_keys_are_reported_not_invented() {
    let f = Fixture::parse(r#"{ "description": "fixture", "denied": ["HKLM\\SOFTWARE\\Policies", "HKLM\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Policies"] }"#).unwrap();
    let t = windows::telemetry(&f, &EN);
    assert_eq!(t.state, State::Unavailable);
    assert_eq!(t.value, "Could not be read");
    assert!(t
        .sources
        .iter()
        .all(|s| s.status == ReadStatus::Denied && s.raw.is_none()));
}

#[test]
fn german_texts() {
    let items = example(Lang::De);
    assert_eq!(
        get(&items, "telemetry").value,
        "Erforderlich (1), durch Richtlinie gesetzt"
    );
    assert_eq!(get(&items, "microphone").value, "Für diesen Benutzer aus");
    assert!(get(&items, "location")
        .change
        .starts_with("Einstellungen > Datenschutz und Sicherheit > Standort"));
    for k in openprivacy_core::text::keys() {
        let (en, de) = openprivacy_core::text::row(k).unwrap();
        assert!(!en.is_empty() && !de.is_empty(), "{k}");
        let vars = |s: &str| {
            let mut v: Vec<String> = s
                .split('{')
                .skip(1)
                .filter_map(|p| p.split_once('}').map(|x| x.0.to_string()))
                .collect();
            v.sort();
            v
        };
        assert_eq!(vars(en), vars(de), "{k}");
        assert!(!de.contains('ß'), "Swiss spelling: {k}");
    }
}

#[test]
fn filetime_conversion() {
    assert_eq!(
        filetime_to_unix(134_405_001_000_000_000),
        Some(1_796_026_500)
    );
    assert_eq!(filetime_to_unix(0), None);
}

#[test]
fn html_and_json_export() {
    let inv = from_fixture(EXAMPLE_FIXTURE, Lang::En).unwrap();
    let html = export::render(&inv, "html").unwrap();
    assert!(html.contains("Fixture data: synthetic Windows 11 example"));
    assert!(html.contains("never touches antivirus"));
    assert!(html.contains(r"HKLM\SOFTWARE\Policies\Microsoft\Windows\DataCollection"));
    assert!(html.contains(
        "&quot;C:\\Users\\Example\\AppData\\Local\\ExampleSync\\sync.exe&quot; --background"
    ));
    assert!(!html.contains("<script"));
    let json: serde_json::Value =
        serde_json::from_str(&export::render(&inv, "json").unwrap()).unwrap();
    assert_eq!(json["origin"], "fixture");
    assert_eq!(
        json["items"][0]["sources"][0]["raw"],
        "1 (REG_DWORD 0x00000001)"
    );
    assert!(export::render(&inv, "pdf").is_err());
    assert_eq!(
        export::esc("<a href='x'>&"),
        "&lt;a href=&#39;x&#39;&gt;&amp;"
    );
    assert_eq!(export::stamp(1_796_026_500), "20261130-081500");
    assert_eq!(
        export::format_time(1_796_026_500, Lang::De),
        "30.11.2026 08:15:00 UTC"
    );
    let (y, m, d, ..) = export::civil(951_782_400);
    assert_eq!((y, m, d), (2000, 2, 29));
}

#[cfg(windows)]
#[test]
fn live_windows_inventory_reads_the_registry() {
    let inv = openprivacy_core::collect(&openprivacy_core::Mode::Live, Lang::En).unwrap();
    assert_eq!(inv.origin, Origin::Live);
    assert_eq!(inv.items.len(), 15);
    assert!(inv.changes.available);
    assert!(inv
        .items
        .iter()
        .flat_map(|i| &i.sources)
        .any(|s| s.status == ReadStatus::Read));
    assert_ne!(get(&inv.items, "tasks").state, State::Unavailable);
}
