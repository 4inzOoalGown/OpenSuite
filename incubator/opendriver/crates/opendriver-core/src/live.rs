use crate::windows::{PnpEntity, SignedDriver, WmiSnapshot};
use wmi::WMIConnection;

const ENTITY: &str = "SELECT DeviceID, Name, PNPClass, Manufacturer, ConfigManagerErrorCode, Status, Service, Present, HardwareID FROM Win32_PnPEntity";
const ENTITY_OLD: &str = "SELECT DeviceID, Name, PNPClass, Manufacturer, ConfigManagerErrorCode, Status, Service, HardwareID FROM Win32_PnPEntity";
const DRIVER: &str = "SELECT DeviceID, DeviceName, DeviceClass, DriverProviderName, DriverVersion, DriverDate, InfName, Signer, IsSigned, Manufacturer FROM Win32_PnPSignedDriver";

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
    match con.raw_query::<SignedDriver>(DRIVER) {
        Ok(v) => snap.drivers = v,
        Err(e) => snap.errors.push(format!("Win32_PnPSignedDriver: {e}")),
    }
    snap
}
