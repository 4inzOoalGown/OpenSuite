#![allow(dead_code)]

use opengarage_core::service::dispatch;
use serde_json::{json, Value};
use std::path::Path;

pub fn call(data: &Path, cmd: &str, args: Value) -> Value {
    dispatch(data, cmd, &args).unwrap_or_else(|e| panic!("{cmd} failed: {}", e.to_json()))
}

pub fn fail(data: &Path, cmd: &str, args: Value) -> opengarage_core::Error {
    match dispatch(data, cmd, &args) {
        Ok(v) => panic!("{cmd} should fail but returned {v}"),
        Err(e) => e,
    }
}

pub fn vehicle(data: &Path, v: Value) -> i64 {
    let mut base =
        json!({ "kind": "car", "name": "Test car", "fuel": "petrol", "currency": "CHF" });
    for (k, x) in v.as_object().unwrap() {
        base[k] = x.clone();
    }
    call(data, "save_vehicle", json!({ "vehicle": base }))["vehicle"]["id"]
        .as_i64()
        .unwrap()
}

pub fn save(data: &Path, kind: &str, vid: i64, rec: Value) -> Value {
    let mut r = rec;
    r["vehicle_id"] = json!(vid);
    call(data, "save", json!({ "kind": kind, "record": r }))
}

pub fn save_err(data: &Path, kind: &str, vid: i64, rec: Value) -> opengarage_core::Error {
    let mut r = rec;
    r["vehicle_id"] = json!(vid);
    fail(data, "save", json!({ "kind": kind, "record": r }))
}

#[allow(clippy::too_many_arguments)]
pub fn fuel(
    data: &Path,
    vid: i64,
    date: &str,
    km: i64,
    litres_milli: i64,
    amount: i64,
    full: bool,
    missed: bool,
) -> i64 {
    save(data, "fuel", vid, json!({ "date": date, "km": km, "quantity": litres_milli, "amount": amount, "full": full, "missed": missed }))["id"]
        .as_i64()
        .unwrap()
}

pub fn parse_csv(s: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut cell = String::new();
    let mut quoted = false;
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    cell.push('"');
                    chars.next();
                } else {
                    quoted = false;
                }
            } else {
                cell.push(c);
            }
        } else {
            match c {
                '"' => quoted = true,
                ',' => row.push(std::mem::take(&mut cell)),
                '\r' => {}
                '\n' => {
                    row.push(std::mem::take(&mut cell));
                    rows.push(std::mem::take(&mut row));
                }
                _ => cell.push(c),
            }
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    rows
}

pub fn col(rows: &[Vec<String>], name: &str) -> Vec<String> {
    let i = rows[0]
        .iter()
        .position(|h| h == name)
        .unwrap_or_else(|| panic!("no column {name}"));
    rows[1..].iter().map(|r| r[i].clone()).collect()
}
