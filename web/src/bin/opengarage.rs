fn main() {
    opensuite_web::main_with(|data, cmd, args| {
        opengarage_core::service::dispatch(data, cmd, args).map_err(|e| e.to_json())
    });
}
