use openphoto_core::auto::suggest;
use openphoto_core::color::{luma, neutralise, rgb_to_hsl, srgb_encode, REF_TEMP};
use openphoto_core::edit::{Crop, Edit, Hsl, OutSpace};
use openphoto_core::img::Img;
use openphoto_core::pipeline::{
    fit, histogram, output_dims, render, render_fit, sample_pre_wb, to_rgb16, to_rgb8, Curve,
};
use openphoto_core::synth;

fn run(src: &Img, e: &Edit) -> Img {
    let full = (src.w, src.h);
    let (w, h) = output_dims(src.w, src.h, e);
    render(src, full, e, (w, h))
}

fn close(a: [f32; 3], b: [f32; 3], tol: f32) -> bool {
    (0..3).all(|c| (a[c] - b[c]).abs() <= tol)
}

fn neutral(p: [f32; 3], rel: f32) -> bool {
    let m = (p[0] + p[1] + p[2]) / 3.0;
    p.iter().all(|c| (c - m).abs() <= rel * m)
}

fn std(img: &Img, x0: usize, x1: usize) -> f32 {
    let v: Vec<f32> = (0..img.h)
        .flat_map(|y| (x0..x1).map(move |x| (x, y)))
        .map(|(x, y)| luma(&img.px(x, y)))
        .collect();
    let m = v.iter().sum::<f32>() / v.len() as f32;
    (v.iter().map(|x| (x - m).powi(2)).sum::<f32>() / v.len() as f32).sqrt()
}

#[test]
fn default_edit_is_lossless() {
    let src = synth::gradient(64, 40);
    assert_eq!(run(&src, &Edit::default()), src);
}

#[test]
fn exposure_plus_one_ev_doubles_linear_values() {
    let src = synth::gradient(64, 40);
    let out = run(
        &src,
        &Edit {
            exposure: 1.0,
            ..Edit::default()
        },
    );
    for (a, b) in src.data.iter().zip(&out.data) {
        assert!((b - 2.0 * a).abs() <= 1e-6 * a.max(1.0), "{a} -> {b}");
    }
    let out = run(
        &src,
        &Edit {
            exposure: -2.0,
            ..Edit::default()
        },
    );
    for (a, b) in src.data.iter().zip(&out.data) {
        assert!((b - a / 4.0).abs() <= 1e-6, "{a} -> {b}");
    }
}

#[test]
fn white_balance_picker_neutralises_a_known_cast() {
    let src = synth::cast(90, 60, [1.0, 0.8, 0.55]);
    let grey = src.px(15, 15);
    assert!(!neutral(grey, 0.05), "fixture has a cast {grey:?}");
    let e = Edit::default();
    let s = sample_pre_wb(&src, (90, 60), &e, (15.0 / 90.0, 15.0 / 60.0), 1600);
    assert!(close(s, grey, 1e-5));
    let (t, tint) = neutralise(s).unwrap();
    assert!(t < REF_TEMP, "a warm cast means a warm illuminant: {t}");
    let out = run(
        &src,
        &Edit {
            temperature: t,
            tint,
            ..Edit::default()
        },
    );
    for (x, y) in [(15, 15), (75, 45)] {
        let p = out.px(x, y);
        assert!(neutral(p, 0.01), "patch at {x},{y} not neutral: {p:?}");
    }
    let g = out.px(15, 15);
    assert!(
        (luma(&g) - luma(&grey)).abs() / luma(&grey) < 0.02,
        "brightness kept {g:?} {grey:?}"
    );
}

#[test]
fn identity_curve_is_lossless() {
    let src = synth::gradient(64, 40);
    let e = Edit {
        curve: vec![[0.0, 0.0], [0.25, 0.25], [1.0, 1.0]],
        ..Edit::default()
    };
    assert!(e.curve_is_identity());
    assert_eq!(run(&src, &e), src);
    let c = Curve::new(&[[0.0, 0.0], [1.0, 1.0]]);
    for i in 0..=1000 {
        let x = i as f32 / 1000.0;
        assert!((c.eval(x) - x).abs() < 1e-6);
    }
    assert_eq!(
        to_rgb16(&run(&src, &e), OutSpace::Srgb),
        to_rgb16(&src, OutSpace::Srgb)
    );
}

#[test]
fn curve_passes_through_its_points_and_stays_monotone() {
    let pts = [[0.0, 0.0], [0.25, 0.15], [0.5, 0.6], [1.0, 1.0]];
    let c = Curve::new(&pts);
    for p in pts {
        assert!((c.eval(p[0]) - p[1]).abs() < 1e-6);
    }
    let mut last = -1.0;
    for i in 0..=200 {
        let y = c.eval(i as f32 / 200.0);
        assert!(y >= last - 1e-6);
        last = y;
    }
    let src = Img::filled(4, 4, [openphoto_core::color::srgb_decode(0.5); 3]);
    let out = run(
        &src,
        &Edit {
            curve: pts.to_vec(),
            ..Edit::default()
        },
    );
    assert!((srgb_encode(out.px(1, 1)[0]) - 0.6).abs() < 1e-4);
}

#[test]
fn contrast_keeps_middle_grey_and_spreads_tones() {
    let src = Img::from_fn(3, 1, |x, _| [[0.05, 0.18, 0.6][x]; 3]);
    let out = run(
        &src,
        &Edit {
            contrast: 60.0,
            ..Edit::default()
        },
    );
    assert!((out.px(1, 0)[0] - 0.18).abs() < 1e-5);
    assert!(out.px(0, 0)[0] < 0.05 && out.px(2, 0)[0] > 0.6);
    let out = run(
        &src,
        &Edit {
            contrast: -60.0,
            ..Edit::default()
        },
    );
    assert!(out.px(0, 0)[0] > 0.05 && out.px(2, 0)[0] < 0.6);
}

#[test]
fn saturation_and_vibrance() {
    let src = Img::from_fn(2, 1, |x, _| {
        if x == 0 {
            [0.6, 0.2, 0.1]
        } else {
            [0.3, 0.27, 0.25]
        }
    });
    let out = run(
        &src,
        &Edit {
            saturation: -100.0,
            ..Edit::default()
        },
    );
    for x in 0..2 {
        let p = out.px(x, 0);
        assert!(neutral(p, 1e-5), "{p:?}");
        assert!((p[0] - luma(&src.px(x, 0))).abs() < 1e-5);
    }
    let out = run(
        &src,
        &Edit {
            vibrance: 100.0,
            ..Edit::default()
        },
    );
    let gain = |x: usize| {
        let (a, b) = (src.px(x, 0), out.px(x, 0));
        (b[0] - b[2]) / (a[0] - a[2])
    };
    assert!(
        gain(1) > gain(0),
        "vibrance boosts muted colours more: {} {}",
        gain(1),
        gain(0)
    );
}

#[test]
fn hsl_moves_only_the_selected_band() {
    let src = Img::from_fn(2, 1, |x, _| {
        if x == 0 {
            [0.5, 0.02, 0.02]
        } else {
            [0.02, 0.05, 0.5]
        }
    });
    let mut hsl = [Hsl::default(); 8];
    hsl[0].h = 100.0;
    hsl[0].s = -50.0;
    let out = run(
        &src,
        &Edit {
            hsl,
            ..Edit::default()
        },
    );
    let h = |p: [f32; 3]| rgb_to_hsl(srgb_encode(p[0]), srgb_encode(p[1]), srgb_encode(p[2]));
    let (h0, s0, _) = h(src.px(0, 0));
    let (h1, s1, _) = h(out.px(0, 0));
    assert!((h1 - h0 - 30.0).abs() < 0.5, "red hue {h0} -> {h1}");
    assert!((s1 - s0 * 0.5).abs() < 0.01);
    assert!(close(out.px(1, 0), src.px(1, 0), 1e-5), "blue untouched");
}

#[test]
fn highlights_and_shadows_target_their_range() {
    let src = Img::from_fn(2, 1, |x, _| [[0.01, 0.8][x]; 3]);
    let out = run(
        &src,
        &Edit {
            highlights: -100.0,
            ..Edit::default()
        },
    );
    assert!(out.px(1, 0)[0] < 0.6, "{:?}", out.px(1, 0));
    assert!((out.px(0, 0)[0] - 0.01).abs() < 1e-6);
    let out = run(
        &src,
        &Edit {
            shadows: 100.0,
            ..Edit::default()
        },
    );
    assert!(out.px(0, 0)[0] > 0.015);
    assert!((out.px(1, 0)[0] - 0.8).abs() < 1e-6);
}

#[test]
fn whites_and_blacks_move_the_end_points() {
    let src = Img::from_fn(2, 1, |x, _| [[0.0, 0.6][x]; 3]);
    let out = run(
        &src,
        &Edit {
            whites: 100.0,
            ..Edit::default()
        },
    );
    assert!((out.px(1, 0)[0] - 1.0).abs() < 1e-5);
    let out = run(
        &src,
        &Edit {
            blacks: 100.0,
            ..Edit::default()
        },
    );
    assert!(out.px(0, 0)[0] > 0.02);
}

#[test]
fn crop_rotate_and_flip_map_pixels() {
    let src = Img::from_fn(8, 4, |x, y| [x as f32, y as f32, 0.0]);
    let e = Edit {
        crop: Crop {
            x: 0.5,
            y: 0.0,
            w: 0.5,
            h: 1.0,
        },
        ..Edit::default()
    };
    let out = run(&src, &e);
    assert_eq!((out.w, out.h), (4, 4));
    assert!(
        close(out.px(0, 0), [4.0, 0.0, 0.0], 1e-4),
        "{:?}",
        out.px(0, 0)
    );
    let out = run(
        &src,
        &Edit {
            rotate: 90,
            ..Edit::default()
        },
    );
    assert_eq!((out.w, out.h), (4, 8));
    assert!(
        close(out.px(0, 0), [0.0, 3.0, 0.0], 1e-4),
        "{:?}",
        out.px(0, 0)
    );
    assert!(close(out.px(3, 0), [0.0, 0.0, 0.0], 1e-4));
    let out = run(
        &src,
        &Edit {
            flip: true,
            ..Edit::default()
        },
    );
    assert!(close(out.px(0, 2), [7.0, 2.0, 0.0], 1e-4));
    let out = run(
        &src,
        &Edit {
            rotate: 180,
            ..Edit::default()
        },
    );
    assert!(close(out.px(0, 0), [7.0, 3.0, 0.0], 1e-4));
}

#[test]
fn straighten_fills_the_frame() {
    let src = Img::filled(60, 40, [0.3, 0.3, 0.3]);
    let mut src2 = src.clone();
    for y in 0..40 {
        src2.set(0, y, [0.0; 3]);
        src2.set(59, y, [0.0; 3]);
    }
    for x in 0..60 {
        src2.set(x, 0, [0.0; 3]);
        src2.set(x, 39, [0.0; 3]);
    }
    let out = run(
        &src2,
        &Edit {
            angle: 10.0,
            ..Edit::default()
        },
    );
    assert_eq!((out.w, out.h), (60, 40));
    for (x, y) in [(1, 1), (58, 1), (1, 38), (58, 38)] {
        assert!(
            out.px(x, y)[0] > 0.25,
            "corner {x},{y} shows outside the image: {:?}",
            out.px(x, y)
        );
    }
}

#[test]
fn lens_corrections_follow_the_documented_model() {
    let w = 101;
    let h = 101;
    let hd = ((w * w + h * h) as f32).sqrt() / 2.0;
    let src = Img::from_fn(w, h, |x, y| {
        let dx = x as f32 + 0.5 - w as f32 / 2.0;
        let dy = y as f32 + 0.5 - h as f32 / 2.0;
        [(dx * dx + dy * dy).sqrt() / hd; 3]
    });
    let mut e = Edit::default();
    e.lens.distortion = 50.0;
    let out = run(&src, &e);
    let k = 0.5 * 0.3;
    let mut s = 1.0f32;
    for _ in 0..30 {
        s -= (s * (1.0 + k * s * s) - 1.0) / (1.0 + 3.0 * k * s * s);
    }
    let r = 0.5 / 2f32.sqrt();
    let expected = s * r * (1.0 + k * s * s * r * r);
    let got = out.px(75, 50)[0];
    assert!(
        (got - expected).abs() < 0.01,
        "radius {got} expected {expected}"
    );
    let flat = Img::filled(40, 30, [0.25; 3]);
    let mut e = Edit::default();
    e.lens.vignetting = 100.0;
    let out = run(&flat, &e);
    assert!((out.px(20, 15)[0] - 0.25).abs() < 0.01);
    assert!(
        out.px(0, 0)[0] > 0.45 && out.px(0, 0)[0] < 0.5,
        "{:?}",
        out.px(0, 0)
    );
    let edge = Img::from_fn(400, 10, |x, _| [f32::from(x >= 360); 3]);
    let mut e = Edit::default();
    e.lens.ca_red = 100.0;
    let out = run(&edge, &e);
    let red_edge = (0..400).find(|x| out.px(*x, 5)[0] > 0.5).unwrap();
    let green_edge = (0..400).find(|x| out.px(*x, 5)[1] > 0.5).unwrap();
    assert!(
        red_edge < green_edge,
        "red channel scaled outward: {red_edge} {green_edge}"
    );
}

#[test]
fn vignette_darkens_corners_only() {
    let src = Img::filled(80, 60, [0.4; 3]);
    let mut e = Edit::default();
    e.vignette.amount = -100.0;
    let out = run(&src, &e);
    assert!((out.px(40, 30)[0] - 0.4).abs() < 1e-5);
    assert!(out.px(0, 0)[0] < 0.2, "{:?}", out.px(0, 0));
}

#[test]
fn sharpening_adds_edge_contrast_not_noise_on_flat_areas() {
    let src = Img::from_fn(40, 10, |x, _| [if x < 20 { 0.1 } else { 0.5 }; 3]);
    let mut e = Edit::default();
    e.sharpen.amount = 100.0;
    let out = run(&src, &e);
    assert!(
        out.px(19, 5)[0] < 0.1 && out.px(20, 5)[0] > 0.5,
        "{:?} {:?}",
        out.px(19, 5),
        out.px(20, 5)
    );
    assert!((out.px(5, 5)[0] - 0.1).abs() < 1e-5 && (out.px(35, 5)[0] - 0.5).abs() < 1e-5);
}

#[test]
fn bilateral_luminance_noise_reduction_keeps_edges() {
    let src = synth::noisy(64, 48, 0.03, 11);
    let mut e = Edit::default();
    e.denoise.luma = 60.0;
    let out = run(&src, &e);
    let (a, b) = (std(&src, 4, 28), std(&out, 4, 28));
    assert!(b < a * 0.6, "noise {a} -> {b}");
    let mean = |img: &Img, x0, x1| img.mean(x0, 0, x1, img.h)[0];
    let step_in = mean(&src, 36, 60) - mean(&src, 4, 28);
    let step_out = mean(&out, 36, 60) - mean(&out, 4, 28);
    assert!(
        (step_out - step_in).abs() / step_in < 0.05,
        "edge {step_in} -> {step_out}"
    );
    let mut e = Edit::default();
    e.denoise.chroma = 80.0;
    let colour = Img::from_fn(32, 32, |x, y| {
        if (x + y) % 2 == 0 {
            [0.3, 0.2, 0.2]
        } else {
            [0.2, 0.2, 0.3]
        }
    });
    let out = run(&colour, &e);
    let p = out.px(16, 16);
    assert!((p[0] - p[2]).abs() < 0.02, "chroma noise averaged {p:?}");
}

#[test]
fn output_encoding_srgb_and_display_p3() {
    let src = Img::from_fn(3, 1, |x, _| {
        [[0.5, 0.5, 0.5], [1.0, 0.0, 0.0], [2.0, -0.1, 0.0]][x]
    });
    let s = to_rgb8(&src, OutSpace::Srgb);
    assert_eq!(&s[0..3], &[188, 188, 188]);
    assert_eq!(&s[6..9], &[255, 0, 0], "clipped to the output range");
    let p = to_rgb8(&src, OutSpace::DisplayP3);
    assert_eq!(&p[3..6], &[234, 51, 35]);
    let w = to_rgb16(&Img::filled(1, 1, [1.0; 3]), OutSpace::DisplayP3);
    assert!(w.iter().all(|v| *v >= 65534), "white stays white {w:?}");
}

#[test]
fn histogram_and_clipping_from_rendered_pixels() {
    let src = Img::from_fn(4, 1, |x, _| {
        [
            [0.0, 0.0, 0.0],
            [1.5, 1.5, 1.5],
            [0.5, 0.5, 0.5],
            [0.5, 0.5, 0.5],
        ][x]
    });
    let h = histogram(&to_rgb8(&src, OutSpace::Srgb));
    assert_eq!(h.pixels, 4);
    assert_eq!(h.r[188], 2);
    assert_eq!(h.l[255], 1);
    assert_eq!(h.l.iter().sum::<u32>(), 4);
    assert!((h.clip_high - 0.25).abs() < 1e-9 && (h.clip_low - 0.25).abs() < 1e-9);
}

#[test]
fn preview_render_is_a_downscaled_full_render() {
    let src = synth::gradient(400, 300);
    let e = Edit {
        exposure: 0.5,
        contrast: 20.0,
        ..Edit::default()
    };
    let small = render_fit(&src, (400, 300), &e, 100);
    assert_eq!((small.w, small.h), (100, 75));
    let full = run(&src, &e);
    let d = full.box_down(4);
    let diff: f32 = small
        .data
        .iter()
        .zip(&d.data)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0, f32::max);
    assert!(diff < 0.02, "max difference {diff}");
    assert_eq!(fit(6000, 4000, 1600, 1600), (1600, 1067));
}

#[test]
fn heuristic_suggestion_from_image_statistics() {
    let src = Img::filled(64, 64, [0.09 * 1.0, 0.09 * 0.8, 0.09 * 0.55]);
    let s = suggest(&src, (64, 64), &Edit::default());
    assert!(s.wb_found);
    let out = run(
        &src,
        &Edit {
            temperature: s.temperature,
            tint: s.tint,
            exposure: s.exposure,
            ..Edit::default()
        },
    );
    let p = out.px(10, 10);
    assert!(neutral(p, 0.02), "{p:?}");
    assert!((luma(&p) - 0.18).abs() < 0.02, "{p:?} {}", s.exposure);
}
