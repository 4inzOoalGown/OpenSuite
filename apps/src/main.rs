#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

macro_rules! apps {
    ($($id:ident: $run:path,)*) => {
        const APPS: &[(&str, fn())] = &[$((stringify!($id), $run)),*];
    };
}

apps! {
    openasset: openasset_app_lib::run,
    openaudit: openaudit_app_lib::run,
    openbackup: openbackup_app_lib::run,
    openbench: openbench_app_lib::launch,
    openbim: openbim_app_lib::run,
    opencable: opencable_app_lib::run,
    opencalc: opencalc_app_lib::run,
    openclean: openclean_app_lib::run,
    opendisk: opendisk_app_lib::run,
    opendns: opendns_app_lib::run,
    opendriver: opendriver_app_lib::run,
    openfps: openfps_app_lib::run,
    opengarage: opengarage_app_lib::run,
    openindex: openindex_app_lib::run,
    openlauncher: openlauncher_app_lib::run,
    openlearn: openlearn_app_lib::run_app,
    openmesh3d: openmesh3d_app_lib::run,
    openmonitor: openmonitor_app_lib::run,
    opennet: opennet_app_lib::run,
    openobd: openobd_app_lib::run,
    openocr: openocr_app_lib::run,
    openparts: openparts_app_lib::run,
    openphoto: openphoto_app_lib::run,
    openprint: openprint_app_lib::run,
    openprivacy: openprivacy_app_lib::run,
    openrecover: openrecover_app_lib::run,
    openschema: openschema_app_lib::run,
    opensearch: opensearch_app_lib::run,
    opensync: opensync_app_lib::run,
    opentransfer: opentransfer_app_lib::run,
    opentranslate: opentranslate_app_lib::run,
    openvault: openvault_app_lib::run,
}

fn main() {
    let arg = std::env::args().nth(1).unwrap_or_default();
    if arg == "--list" {
        APPS.iter().for_each(|(id, _)| println!("{id}"));
        return;
    }
    match APPS.iter().find(|(id, _)| *id == arg) {
        Some((_, run)) => run(),
        None => {
            eprintln!("OpenApps <app>, OpenApps --list");
            std::process::exit(2);
        }
    }
}
