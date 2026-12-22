use openlauncher_core::env::{Env, Os};
use openlauncher_core::launch::SystemSpawner;
use openlauncher_core::playlog::{self, EndReason, Record, Session};
use openlauncher_core::playstats::{compute, Offset, Period, PlayStats, Unit, Zone};
use openlauncher_core::service::{Host, Wait};
use serde_json::json;
use std::sync::Arc;

const MIN: i64 = 60_000;
const H: i64 = 60 * MIN;
const D: i64 = 24 * H;
const DEC_22: i64 = 1_797_897_600_000;
const MAR_29: i64 = 1_774_742_400_000;
const OCT_25: i64 = 1_792_886_400_000;

fn zurich() -> Zone {
    let o = |from, minutes| Offset { from, minutes };
    Zone::new(vec![
        o(MAR_29 - 100 * D, 60),
        o(MAR_29 + H, 120),
        o(OCT_25 + H, 60),
    ])
    .unwrap()
}

fn fixed(minutes: i32) -> Zone {
    Zone::new(vec![Offset { from: 0, minutes }]).unwrap()
}

fn s(key: &str, start: i64, end: Option<i64>) -> Session {
    Session {
        session: format!("s{start}"),
        key: key.into(),
        start,
        end,
        duration_ms: end.map(|e| e - start),
        tracked: true,
        exit: None,
        end_reason: None,
        command: String::new(),
    }
}

fn bars(p: &PlayStats) -> Vec<(&str, i64)> {
    p.buckets
        .iter()
        .filter(|b| b.play_ms > 0)
        .map(|b| (b.date.as_str(), b.play_ms / MIN))
        .collect()
}

#[test]
fn empty_log() {
    for (p, unit, n) in [
        (Period::Week, Unit::Day, 7),
        (Period::Month, Unit::Day, 30),
        (Period::Year, Unit::Month, 12),
        (Period::All, Unit::Day, 1),
    ] {
        let r = compute(&[], p, &zurich(), DEC_22 + 12 * H);
        assert_eq!((r.unit, r.buckets.len()), (unit, n));
        assert_eq!(
            (r.total.play_ms, r.total.sessions, r.games_total),
            (0, 0, 0)
        );
        assert_eq!(r.to, DEC_22 + 23 * H);
        assert!(r.buckets.windows(2).all(|w| w[0].end == w[1].start));
    }
}

#[test]
fn midnight_is_the_local_one() {
    let list = [s(
        "manual:a",
        DEC_22 - 2 * H + 30 * MIN,
        Some(DEC_22 - 15 * MIN),
    )];
    let r = compute(&list, Period::Week, &zurich(), DEC_22 + 12 * H);
    assert_eq!(bars(&r), [("2026-12-21", 30), ("2026-12-22", 45)]);
    assert_eq!((r.total.play_ms, r.total.sessions), (75 * MIN, 1));
    let r = compute(&list, Period::Week, &fixed(0), DEC_22 + 12 * H);
    assert_eq!(bars(&r), [("2026-12-21", 75)]);
    let r = compute(&list, Period::Week, &fixed(-300), DEC_22 + 12 * H);
    assert_eq!(bars(&r), [("2026-12-21", 75)]);
}

#[test]
fn only_the_part_inside_the_period_counts() {
    let z = zurich();
    let from = DEC_22 - 6 * D - H;
    let list = [
        s("manual:a", from - 2 * H, Some(from + H)),
        s("manual:b", from - 2 * H, Some(from)),
        s("manual:c", from, Some(from)),
        s("manual:d", DEC_22 + 5 * D, Some(DEC_22 + 5 * D + H)),
    ];
    let r = compute(&list, Period::Week, &z, DEC_22 + 12 * H);
    assert_eq!(r.from, from);
    assert_eq!(r.total.play_ms, H);
    assert_eq!(r.total.sessions, 2);
    assert_eq!(bars(&r), [("2026-12-16", 60)]);
    assert_eq!(
        r.games.iter().map(|g| g.key.as_str()).collect::<Vec<_>>(),
        ["manual:a", "manual:c"]
    );
    let r = compute(&list, Period::All, &z, DEC_22 + 12 * H);
    assert_eq!((r.total.play_ms, r.total.sessions), (5 * H, 3));
    assert_eq!(r.buckets.len(), 8);
}

#[test]
fn month_borders_and_twelve_months() {
    let dec_1 = DEC_22 - 21 * D - H;
    let list = [s("manual:a", dec_1 - 20 * MIN, Some(dec_1 + 40 * MIN))];
    let r = compute(&list, Period::Year, &zurich(), DEC_22 + 12 * H);
    assert_eq!(
        (r.buckets[0].date.as_str(), r.buckets[11].date.as_str()),
        ("2026-01-01", "2026-12-01")
    );
    assert_eq!(bars(&r), [("2026-11-01", 20), ("2026-12-01", 40)]);
    assert_eq!(r.buckets[11].end, r.to);
    let r = compute(&list, Period::Month, &zurich(), DEC_22 + 12 * H);
    assert_eq!(bars(&r), [("2026-11-30", 20), ("2026-12-01", 40)]);
}

#[test]
fn clock_changes() {
    let z = zurich();
    let r = compute(
        &[s(
            "manual:a",
            MAR_29 - H - 30 * MIN,
            Some(MAR_29 + 22 * H + 30 * MIN),
        )],
        Period::Week,
        &z,
        MAR_29 + 2 * D,
    );
    assert_eq!(
        bars(&r),
        [
            ("2026-03-28", 30),
            ("2026-03-29", 23 * 60),
            ("2026-03-30", 30)
        ]
    );
    let day = r.buckets.iter().find(|b| b.date == "2026-03-29").unwrap();
    assert_eq!(day.end - day.start, 23 * H);
    let r = compute(
        &[s("manual:a", OCT_25 - 2 * H, Some(OCT_25 + 23 * H))],
        Period::Week,
        &z,
        OCT_25 + 2 * D,
    );
    assert_eq!(bars(&r), [("2026-10-25", 25 * 60)]);
}

#[test]
fn clock_change_at_midnight() {
    let o = |from, minutes| Offset { from, minutes };
    let t = DEC_22 + 3 * H;
    let forward = Zone::new(vec![o(0, -180), o(t, -120)]).unwrap();
    let day = forward.day(t);
    assert_eq!(forward.day_start(day), t);
    assert_eq!(forward.day(t - 1), day - 1);
    let back = Zone::new(vec![o(0, -180), o(t, -240)]).unwrap();
    assert_eq!(back.day(t), day - 1);
    assert_eq!(back.day_start(day), t + H);
    let r = compute(
        &[s("manual:a", t - H, Some(t + 2 * H))],
        Period::Week,
        &back,
        t + 5 * H,
    );
    assert_eq!(bars(&r), [("2026-12-21", 120), ("2026-12-22", 60)]);
}

#[test]
fn running_store_and_estimated_sessions() {
    let now = DEC_22 + 12 * H;
    let mut store = s("steam:70", now - 3 * H, None);
    store.tracked = false;
    let mut est = s("manual:a", now - 5 * H, Some(now - 4 * H));
    est.end_reason = Some(EndReason::Estimated);
    let running = s("manual:a", now - H, None);
    let mut done = s("manual:b", now - 2 * H, Some(now - H));
    done.end = Some(now - H);
    let r = compute(&[running, done, store, est], Period::Week, &zurich(), now);
    assert_eq!(r.total.play_ms, 2 * H);
    assert_eq!(
        (
            r.total.sessions,
            r.total.tracked_sessions,
            r.total.partial_sessions
        ),
        (4, 2, 1)
    );
    let g: Vec<(&str, i64, u32, u32)> = r
        .games
        .iter()
        .map(|g| {
            (
                g.key.as_str(),
                g.sum.play_ms / MIN,
                g.sum.sessions,
                g.sum.tracked_sessions,
            )
        })
        .collect();
    assert_eq!(
        g,
        [
            ("manual:a", 60, 2, 1),
            ("manual:b", 60, 1, 1),
            ("steam:70", 0, 1, 0)
        ]
    );
}

#[test]
fn all_time_unit_follows_the_length() {
    let now = DEC_22 + 12 * H;
    let unit = |start: i64| {
        let r = compute(
            &[s("manual:a", start, Some(start + H))],
            Period::All,
            &zurich(),
            now,
        );
        assert_eq!(r.total.play_ms, H, "{start}");
        assert_eq!(r.buckets.iter().map(|b| b.play_ms).sum::<i64>(), H);
        (r.unit, r.buckets.len())
    };
    assert_eq!(unit(now - 30 * D), (Unit::Day, 31));
    assert_eq!(unit(now - 31 * D), (Unit::Month, 2));
    assert_eq!(unit(now - 1050 * D), (Unit::Month, 35));
    assert_eq!(unit(now - 1500 * D), (Unit::Year, 5));
    assert_eq!(unit(0), (Unit::Year, 57));
    let odd = [
        s("manual:a", i64::MIN / 2, Some(-1)),
        s("manual:a", now, Some(i64::MAX / 2)),
    ];
    let r = compute(&odd, Period::All, &zurich(), now);
    assert_eq!(r.total.play_ms, r.to - now);
}

#[test]
fn top_games_are_limited() {
    let now = DEC_22 + 12 * H;
    let list: Vec<Session> = (1..=25)
        .map(|i| {
            s(
                &format!("manual:g{i:02}"),
                now - 10 * H,
                Some(now - 10 * H + i * MIN),
            )
        })
        .collect();
    let r = compute(&list, Period::Week, &zurich(), now);
    assert_eq!((r.games.len(), r.games_total), (20, 25));
    assert_eq!(r.games[0].key, "manual:g25");
}

#[test]
fn service_command_and_bad_arguments() {
    let d = tempfile::tempdir().unwrap();
    let h = Host::new(
        d.path().join("data"),
        Env::under(d.path(), Os::Linux),
        Arc::new(SystemSpawner),
        Wait::Foreground,
    );
    let call = |v| h.dispatch("play_stats", &v);
    let off = json!([{ "from": 0, "minutes": 60 }]);
    let now = DEC_22 + 12 * H;
    let r = call(json!({ "period": "7d", "offsets": off, "now": now })).unwrap();
    assert_eq!((&r["sessions"], &r["games"]), (&json!(0), &json!([])));
    playlog::append(
        &h.data,
        &[
            Record::Start {
                session: "a".into(),
                key: "manual:x".into(),
                at: now - 2 * H,
                tracked: true,
                command: "x".into(),
            },
            Record::End {
                session: "a".into(),
                at: now - H,
                exit: None,
                reason: Some(EndReason::LauncherClosed),
            },
        ],
    )
    .unwrap();
    let r = call(json!({ "period": "30d", "offsets": off, "now": now })).unwrap();
    assert_eq!(r["unit"], "day");
    assert_eq!(r["play_ms"], H);
    assert_eq!(r["partial_sessions"], 1);
    assert_eq!(
        r["games"][0],
        json!({ "key": "manual:x", "play_ms": H, "sessions": 1, "tracked_sessions": 1, "partial_sessions": 1 })
    );
    for bad in [
        json!({ "period": "7d" }),
        json!({ "period": "1d", "offsets": off }),
        json!({ "period": "7d", "offsets": [] }),
        json!({ "period": "7d", "offsets": [{ "from": 0, "minutes": 2000 }] }),
        json!({ "period": "7d", "offsets": [{ "from": 5, "minutes": 0 }, { "from": 5, "minutes": 60 }] }),
        json!({ "period": "7d", "offsets": off, "now": -1 }),
        json!({ "period": "7d", "offsets": off, "now": i64::MAX }),
    ] {
        assert!(call(bad.clone()).is_err(), "{bad}");
    }
}
