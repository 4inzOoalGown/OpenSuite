use serde_json::{json, Value};

// stdin: { cmd, args } → stdout: { ok } oder { err }
pub fn main_with(f: impl FnOnce(&std::path::Path, &str, &Value) -> Result<Value, String>) {
    let mut req: Value = serde_json::from_reader(std::io::stdin()).expect("request");
    let args = req["args"].take();
    let cmd = req["cmd"].as_str().unwrap_or_default();
    let out = match f("/OpenSuite".as_ref(), cmd, &args) {
        Ok(v) => json!({ "ok": v }),
        Err(e) => json!({ "err": e }),
    };
    serde_json::to_writer(std::io::stdout().lock(), &out).expect("response");
}
