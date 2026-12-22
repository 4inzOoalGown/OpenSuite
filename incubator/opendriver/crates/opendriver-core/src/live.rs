use crate::computer::{self, WmiComputer};
use crate::windows::{PnpEntity, SignedDriver, WmiSnapshot};
use serde::de::DeserializeOwned;
use wmi::WMIConnection;

const ENTITY: &str = "SELECT DeviceID, Name, PNPClass, Manufacturer, ConfigManagerErrorCode, Status, Service, Present, HardwareID FROM Win32_PnPEntity";
const ENTITY_OLD: &str = "SELECT DeviceID, Name, PNPClass, Manufacturer, ConfigManagerErrorCode, Status, Service, HardwareID FROM Win32_PnPEntity";
const DRIVER: &str = "SELECT DeviceID, DeviceName, DeviceClass, DriverProviderName, DriverVersion, DriverDate, InfName, Signer, IsSigned, Manufacturer, Location FROM Win32_PnPSignedDriver";
const DRIVER_OLD: &str = "SELECT DeviceID, DeviceName, DeviceClass, DriverProviderName, DriverVersion, DriverDate, InfName, Signer, IsSigned, Manufacturer FROM Win32_PnPSignedDriver";

pub fn snapshot() -> WmiSnapshot {
    let mut snap = WmiSnapshot::default();
    let con = match WMIConnection::new() {
        Ok(c) => c,
        Err(e) => {
            snap.errors.push(format!("WMI connection failed: {e}"));
            return snap;
        }
    };
    match con
        .raw_query::<PnpEntity>(ENTITY)
        .or_else(|_| con.raw_query::<PnpEntity>(ENTITY_OLD))
    {
        Ok(v) => snap.entities = v,
        Err(e) => snap.errors.push(format!("Win32_PnPEntity: {e}")),
    }
    match con
        .raw_query::<SignedDriver>(DRIVER)
        .or_else(|_| con.raw_query::<SignedDriver>(DRIVER_OLD))
    {
        Ok(v) => snap.drivers = v,
        Err(e) => snap.errors.push(format!("Win32_PnPSignedDriver: {e}")),
    }
    snap
}

fn rows<T: DeserializeOwned>(con: &WMIConnection, sql: &str, errors: &mut Vec<String>) -> Vec<T> {
    con.raw_query::<T>(sql).unwrap_or_else(|e| {
        let class = sql
            .split(" FROM ")
            .nth(1)
            .and_then(|s| s.split(' ').next())
            .unwrap_or(sql);
        errors.push(format!("{class}: {e}"));
        Vec::new()
    })
}

pub fn computer() -> WmiComputer {
    let mut c = WmiComputer::default();
    let con = match WMIConnection::new() {
        Ok(c) => c,
        Err(e) => {
            c.errors
                .push(format!("{}: {e}", computer::CONNECTION_FAILED));
            return c;
        }
    };
    let e = &mut c.errors;
    c.system = rows(&con, computer::Q_SYSTEM, e);
    c.board = rows(&con, computer::Q_BOARD, e);
    c.bios = rows(&con, computer::Q_BIOS, e);
    c.os = rows(&con, computer::Q_OS, e);
    c.cpu = rows(&con, computer::Q_CPU, e);
    c.memory = rows(&con, computer::Q_MEMORY, e);
    c.video = rows(&con, computer::Q_VIDEO, e);
    c.network = rows(&con, computer::Q_NETWORK, e);
    c.physical_disks = WMIConnection::with_namespace_path("ROOT\\Microsoft\\Windows\\Storage")
        .map(|s| rows(&s, computer::Q_PHYSICAL_DISK, &mut Vec::new()))
        .unwrap_or_default();
    if c.physical_disks.is_empty() {
        c.disks = rows(&con, computer::Q_DISK, e);
    }
    c
}
