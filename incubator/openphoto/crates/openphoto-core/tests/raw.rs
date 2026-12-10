#![cfg(feature = "raw")]
use openphoto_core::decode::decode;
use openphoto_core::synth;

fn neutral(p: [f32; 3], rel: f32) -> bool {
    let m = (p[0] + p[1] + p[2]) / 3.0;
    p.iter().all(|c| (c - m).abs() <= rel * m)
}

#[test]
fn synthetic_dng_is_decoded_white_balanced_and_in_linear_light() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sensor.dng");
    let scene = synth::patches(96, 64);
    synth::dng(&path, &scene, [1.0, 0.8, 0.5]).unwrap();
    let d = decode(&path).unwrap();
    assert!(d.raw);
    assert_eq!((d.img.w, d.img.h), (96, 64));
    let grey = d.img.mean(6, 6, 26, 26);
    let white = d.img.mean(70, 38, 90, 58);
    let red = d.img.mean(70, 6, 90, 26);
    assert!(neutral(grey, 0.03), "grey patch {grey:?}");
    assert!(neutral(white, 0.03), "white patch {white:?}");
    let ratio = white[1] / grey[1];
    assert!(
        (ratio - 0.8 / 0.18).abs() / (0.8 / 0.18) < 0.05,
        "linear response {ratio}"
    );
    assert!(
        red[0] > 3.0 * red[1] && red[0] > 3.0 * red[2],
        "red patch {red:?}"
    );
}

#[test]
fn damaged_raw_file_is_an_error_not_a_crash() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cut.dng");
    let scene = synth::patches(32, 32);
    synth::dng(&path, &scene, [1.0, 1.0, 1.0]).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    std::fs::write(&path, &bytes[..bytes.len() / 3]).unwrap();
    let e = decode(&path).err().expect("must fail");
    assert_eq!(e.code, "decode_failed");
    std::fs::write(&path, b"II*\0garbage").unwrap();
    assert!(decode(&path).is_err());
}
