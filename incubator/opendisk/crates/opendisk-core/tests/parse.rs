mod fixtures;

use fixtures::*;
use opendisk_core::parse::{self, ParseError};
use opendisk_core::Avail;

#[test]
fn device_descriptor_reads_strings_bus_and_removable() {
    let b = device_descriptor(
        "Samsung ",
        "SSD 980 PRO 1TB  ",
        "5B2QGXA7",
        "S5GXNF0R123456",
        17,
        false,
    );
    let d = parse::device_descriptor(&b).unwrap();
    assert_eq!(d.vendor.as_deref(), Some("Samsung"));
    assert_eq!(d.product.as_deref(), Some("SSD 980 PRO 1TB"));
    assert_eq!(d.revision.as_deref(), Some("5B2QGXA7"));
    assert_eq!(d.serial.as_deref(), Some("S5GXNF0R123456"));
    assert_eq!(parse::bus_name(d.bus), Some("nvme"));
    assert!(!d.removable);

    let usb = parse::device_descriptor(&device_descriptor("", "Flash Disk", "1.00", "", 7, true))
        .unwrap();
    assert_eq!(usb.vendor, None);
    assert_eq!(usb.serial, None);
    assert!(usb.removable);
    assert_eq!(parse::bus_name(usb.bus), Some("usb"));
    assert_eq!(parse::bus_name(99), None);
}

#[test]
fn device_descriptor_rejects_short_and_garbled_responses() {
    let b = device_descriptor("A", "B", "C", "D", 11, false);
    assert_eq!(
        parse::device_descriptor(&b[..20]),
        Err(ParseError::Short { need: 36, got: 20 })
    );
    let mut bad = b.clone();
    put32(&mut bad, 4, 8);
    assert!(matches!(
        parse::device_descriptor(&bad),
        Err(ParseError::Invalid(_))
    ));
    let mut out_of_range = b.clone();
    put32(&mut out_of_range, 16, 5000);
    put32(&mut out_of_range, 24, 3);
    let d = parse::device_descriptor(&out_of_range).unwrap();
    assert_eq!(d.product, None);
    assert_eq!(d.serial, None);
    let truncated = &b[..b.len() - 3];
    let d = parse::device_descriptor(truncated).unwrap();
    assert_eq!(d.vendor.as_deref(), Some("A"));
    assert_eq!(d.serial.as_deref(), None);
}

#[test]
fn geometry_seek_penalty_and_temperature() {
    let mut g = vec![0u8; 40];
    put32(&mut g, 20, 512);
    put64(&mut g, 24, 1_000_204_886_016);
    assert_eq!(parse::geometry_ex(&g), Ok((1_000_204_886_016, 512)));
    assert!(matches!(
        parse::geometry_ex(&g[..16]),
        Err(ParseError::Short { .. })
    ));
    put64(&mut g, 24, 0);
    assert!(matches!(
        parse::geometry_ex(&g),
        Err(ParseError::Invalid(_))
    ));

    let mut s = vec![0u8; 12];
    put32(&mut s, 0, 12);
    put32(&mut s, 4, 12);
    assert_eq!(parse::seek_penalty(&s), Ok(false));
    s[8] = 1;
    assert_eq!(parse::seek_penalty(&s), Ok(true));
    put32(&mut s, 4, 0);
    assert!(parse::seek_penalty(&s).is_err());
    assert!(parse::seek_penalty(&s[..4]).is_err());

    let t = parse::temperature(&temperature_descriptor(84, 77, &[41])).unwrap();
    assert_eq!(
        (t.current, t.warning, t.critical),
        (Some(41.0), Some(77.0), Some(84.0))
    );
    let t = parse::temperature(&temperature_descriptor(0, 0, &[i16::MIN])).unwrap();
    assert_eq!((t.current, t.warning, t.critical), (None, None, None));
    assert!(matches!(
        parse::temperature(&temperature_descriptor(84, 77, &[])),
        Err(ParseError::Invalid(_))
    ));
    assert!(matches!(
        parse::temperature(&temperature_descriptor(84, 77, &[40])[..30]),
        Err(ParseError::Short { .. })
    ));
}

#[test]
fn nvme_query_matches_the_documented_layout() {
    let q = parse::nvme_log_query(parse::NVME_LOG_HEALTH);
    assert_eq!(q.len(), 8 + 40 + 512);
    assert_eq!(parse::u32le(&q, 0), 50);
    assert_eq!(parse::u32le(&q, 8), 3);
    assert_eq!(parse::u32le(&q, 12), 2);
    assert_eq!(parse::u32le(&q, 16), 2);
    assert_eq!(parse::u32le(&q, 24), 40);
    assert_eq!(parse::u32le(&q, 28), 512);
}

#[test]
fn nvme_health_log_is_decoded() {
    let resp = protocol_response(&nvme_log(&nvme_example()));
    let data = parse::protocol_data(&resp, 512).unwrap();
    let l = parse::nvme_health_log(data).unwrap();
    assert_eq!(l.critical_warning, 0);
    assert_eq!(l.temperature_c, Some(37.9));
    assert_eq!(l.available_spare, Some(100));
    assert_eq!(l.available_spare_threshold, Some(10));
    assert_eq!(l.percentage_used, 3);
    assert_eq!(l.data_read_bytes, 25_000_000 * 512_000);
    assert_eq!(l.data_written_bytes, 18_000_000 * 512_000);
    assert_eq!(l.power_cycles, 1_234);
    assert_eq!(l.power_on_hours, 5_678);
    assert_eq!(l.unsafe_shutdowns, 42);
    assert_eq!(l.media_errors, 0);
    assert_eq!(l.error_log_entries, 7);
}

#[test]
fn nvme_health_log_handles_unsupported_short_and_garbled_pages() {
    let full = nvme_log(&nvme_example());
    assert_eq!(
        parse::nvme_health_log(&full[..200]),
        Err(ParseError::Short {
            need: 512,
            got: 200
        })
    );
    assert!(matches!(
        parse::nvme_health_log(&[0xFF; 512]),
        Err(ParseError::Invalid(_))
    ));
    assert!(matches!(
        parse::nvme_health_log(&[0; 512]),
        Err(ParseError::Invalid(_))
    ));

    let mut odd = nvme_example();
    odd.kelvin = 0;
    odd.spare = 180;
    odd.units_written = u128::MAX;
    let l = parse::nvme_health_log(&nvme_log(&odd)).unwrap();
    assert_eq!(l.temperature_c, None);
    assert_eq!(l.available_spare, None);
    assert_eq!(l.data_written_bytes, u64::MAX);

    let resp = protocol_response(&full);
    let mut wrong_version = resp.clone();
    put32(&mut wrong_version, 0, 12);
    assert!(matches!(
        parse::protocol_data(&wrong_version, 512),
        Err(ParseError::Invalid(_))
    ));
    let mut short_len = resp.clone();
    put32(&mut short_len, 28, 64);
    assert!(matches!(
        parse::protocol_data(&short_len, 512),
        Err(ParseError::Invalid(_))
    ));
    assert!(matches!(
        parse::protocol_data(&resp[..300], 512),
        Err(ParseError::Short { .. })
    ));
    assert!(matches!(
        parse::protocol_data(&resp[..20], 512),
        Err(ParseError::Short { .. })
    ));
}

#[test]
fn ata_smart_table_with_thresholds() {
    let data = smart_data(&smart_example());
    let thr = smart_thresholds(&[(1, 6), (5, 36), (9, 0), (12, 20), (194, 0), (197, 0)]);
    let a = parse::ata_smart(&data, Some(&thr)).unwrap();
    assert_eq!(a.len(), 7);
    assert_eq!(a[0].id, 1);
    assert_eq!(a[0].name, "Raw read error rate");
    assert!(a[0].prefailure);
    assert_eq!((a[0].current, a[0].worst), (117, 99));
    assert_eq!(a[0].threshold, Avail::ok(6));
    assert_eq!(a[1].raw, 8);
    assert_eq!(a[2].name, "Power-on hours");
    assert!(!a[2].prefailure);
    assert!(matches!(a[6].threshold, Avail::Unavailable { .. }));
    assert_eq!(parse::ata_power_on_hours(&a), Some(20_345));
    assert_eq!(parse::ata_power_cycles(&a), Some(512));
    assert_eq!(parse::ata_temperature(&a), Some(36.0));
}

#[test]
fn ata_smart_handles_missing_short_and_garbled_data() {
    let data = smart_data(&smart_example());
    let a = parse::ata_smart(&data, None).unwrap();
    assert!(a
        .iter()
        .all(|x| x.threshold.reason() == Some("SMART thresholds were not read")));
    let a = parse::ata_smart(&data, Some(&[0u8; 100])).unwrap();
    assert!(a[0].threshold.reason().unwrap().contains("too short"));
    let mut bad_thr = smart_thresholds(&[(1, 6)]);
    bad_thr[100] ^= 0x55;
    let a = parse::ata_smart(&data, Some(&bad_thr)).unwrap();
    assert!(a[0].threshold.reason().unwrap().contains("checksum"));

    assert_eq!(
        parse::ata_smart(&data[..511], None),
        Err(ParseError::Short {
            need: 512,
            got: 511
        })
    );
    let mut garbled = data.clone();
    garbled[40] ^= 0xA5;
    assert!(
        matches!(parse::ata_smart(&garbled, None), Err(ParseError::Invalid(m)) if m.contains("checksum"))
    );
    assert!(matches!(
        parse::ata_smart(&smart_data(&[]), None),
        Err(ParseError::Invalid(_))
    ));
    assert_eq!(parse::smart_name(250), "Vendor specific");
}

#[test]
fn gpt_layout_with_names_and_types() {
    let b = layout(
        1,
        &[
            Entry::Gpt {
                number: 2,
                start: 273_678_336,
                len: 999_000_000_000,
                guid: BASIC,
                name: "Basic data partition",
            },
            Entry::Gpt {
                number: 1,
                start: 1_048_576,
                len: 272_629_760,
                guid: EFI,
                name: "EFI system partition",
            },
        ],
    );
    let l = parse::drive_layout(&b).unwrap();
    assert_eq!(l.style, "gpt");
    assert_eq!(l.entries.len(), 2);
    assert_eq!(l.entries[0].number, 1);
    assert_eq!(l.entries[0].type_id, EFI);
    assert_eq!(l.entries[0].name.as_deref(), Some("EFI system partition"));
    assert_eq!(parse::partition_kind(&l.entries[0].type_id), Some("efi"));
    assert_eq!(parse::partition_kind(&l.entries[1].type_id), Some("basic"));
    assert_eq!(l.entries[1].start, 273_678_336);
}

#[test]
fn mbr_and_raw_layouts() {
    let b = layout(
        0,
        &[
            Entry::Mbr {
                number: 1,
                start: 1_048_576,
                len: 31_000_000_000,
                kind: 0x0C,
            },
            Entry::Mbr {
                number: 0,
                start: 0,
                len: 0,
                kind: 0,
            },
            Entry::Mbr {
                number: 0,
                start: 0,
                len: 0,
                kind: 0,
            },
            Entry::Mbr {
                number: 0,
                start: 0,
                len: 0,
                kind: 0,
            },
        ],
    );
    let l = parse::drive_layout(&b).unwrap();
    assert_eq!(l.style, "mbr");
    assert_eq!(l.entries.len(), 1);
    assert_eq!(l.entries[0].type_id, "0x0C");
    assert_eq!(l.entries[0].name, None);
    assert_eq!(parse::partition_kind("0x0C"), Some("fat32"));
    assert_eq!(parse::partition_kind("0x83"), Some("linux"));
    assert_eq!(parse::partition_kind("0xee"), Some("gpt-protective"));
    assert_eq!(
        parse::partition_kind("0fc63daf-8483-4772-8e79-3d69d8477de4"),
        Some("linux")
    );
    assert_eq!(
        parse::partition_kind("12345678-1234-1234-1234-123456789ABC"),
        Some("other")
    );
    assert_eq!(parse::partition_kind("garbage"), None);

    let raw = parse::drive_layout(&layout(2, &[])).unwrap();
    assert_eq!((raw.style, raw.entries.len()), ("raw", 0));
}

#[test]
fn layout_rejects_short_and_garbled_responses() {
    let b = layout(
        1,
        &[Entry::Gpt {
            number: 1,
            start: 1 << 20,
            len: 1 << 30,
            guid: BASIC,
            name: "",
        }],
    );
    assert!(matches!(
        parse::drive_layout(&b[..100]),
        Err(ParseError::Short {
            need: 192,
            got: 100
        })
    ));
    assert!(matches!(
        parse::drive_layout(&b[..10]),
        Err(ParseError::Short { .. })
    ));
    let mut style = b.clone();
    put32(&mut style, 0, 9);
    assert!(matches!(
        parse::drive_layout(&style),
        Err(ParseError::Invalid(_))
    ));
    let mut count = b.clone();
    put32(&mut count, 4, 100_000);
    assert!(matches!(
        parse::drive_layout(&count),
        Err(ParseError::Invalid(_))
    ));
    let mut negative = b.clone();
    put64(&mut negative, 48 + 16, u64::MAX);
    assert_eq!(parse::drive_layout(&negative).unwrap().entries.len(), 0);
    assert_eq!(parse::drive_layout(&b).unwrap().entries[0].name, None);
}

#[test]
fn volume_extents_are_decoded() {
    let mut b = vec![0u8; 8 + 24];
    put32(&mut b, 0, 1);
    put32(&mut b, 8, 2);
    put64(&mut b, 16, 273_678_336);
    put64(&mut b, 24, 999_000_000_000);
    assert_eq!(
        parse::volume_extents(&b),
        Ok(vec![(2, 273_678_336, 999_000_000_000)])
    );
    assert!(matches!(
        parse::volume_extents(&b[..20]),
        Err(ParseError::Short { .. })
    ));
    put32(&mut b, 0, 0);
    assert!(matches!(
        parse::volume_extents(&b),
        Err(ParseError::Invalid(_))
    ));
}
