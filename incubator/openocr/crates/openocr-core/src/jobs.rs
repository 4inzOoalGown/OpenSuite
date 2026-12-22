use crate::engine::{self, EngineInfo, RunOptions};
use crate::ocr::OcrPage;
use crate::pages::{self, Kind};
use crate::prep::{self, PrepReport};
use crate::store::{DocOptions, Settings, Store};
use crate::{now_ms, Error, Result};
use image::DynamicImage;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Progress {
    pub doc: i64,
    pub name: String,
    pub page: usize,
    pub pages: usize,
    pub stage: &'static str,
    pub started: i64,
    pub pages_done: usize,
}

#[derive(Default)]
pub struct Runner {
    pub current: Mutex<Option<Progress>>,
    pub cancel: AtomicBool,
    pub cancel_doc: Mutex<Option<i64>>,
    pub worker: Mutex<bool>,
}

pub struct PageOutcome {
    pub ocr: OcrPage,
    pub report: PrepReport,
    pub dpi: f32,
}

pub fn effective_dpi(page_dpi: Option<f64>, opts: &DocOptions, settings: &Settings) -> f32 {
    opts.dpi
        .map(|d| d as f32)
        .or(page_dpi.map(|d| d as f32))
        .unwrap_or(settings.default_dpi as f32)
        .clamp(50.0, 2400.0)
}

fn write_png(img: &image::GrayImage, path: &Path) -> Result<()> {
    img.save_with_format(path, image::ImageFormat::Png)
        .map_err(|e| {
            Error::new("io", format!("{}: {e}", path.display()))
                .with("path", path.display().to_string())
        })
}

#[allow(clippy::too_many_arguments)]
pub fn process_page(
    exe: &Path,
    osd: bool,
    original: DynamicImage,
    dpi: f32,
    opts: &DocOptions,
    timeout: Duration,
    work: &Path,
    cancel: &AtomicBool,
    stage: &dyn Fn(&'static str),
) -> Result<PageOutcome> {
    let mut report = PrepReport::default();
    let mut quarter = opts.prep.rotate % 4;
    let (rotated, _) = prep::rotate_quarter(original.clone(), quarter);
    if opts.prep.auto_rotate {
        if osd {
            stage("orientation");
            let p = work.join("osd.png");
            write_png(&rotated.to_luma8(), &p)?;
            let o = engine::detect_orientation(exe, &p, dpi.round() as u32, cancel)?;
            let _ = std::fs::remove_file(&p);
            report.osd_rotation = o.rotate;
            report.osd_confidence = o.confidence;
            report.osd_note = o.note;
            if let (Some(r), Some(c)) = (o.rotate, o.confidence) {
                if r != 0 && c >= 2.0 {
                    quarter = (quarter + r) % 4;
                } else if r != 0 {
                    report.osd_note = Some("low_confidence".into());
                }
            }
        } else {
            report.osd_note = Some("osd_not_installed".into());
        }
    }
    if cancel.load(Ordering::SeqCst) {
        return Err(Error::new("cancelled", "recognition was cancelled"));
    }
    let skew = if opts.prep.deskew {
        stage("deskew");
        let (r, _) = prep::rotate_quarter(original.clone(), quarter);
        prep::measure_skew(&r.to_luma8(), 15.0)
    } else {
        None
    };
    stage("prepare");
    let (aligned, to_original) = prep::geometry(original, quarter, skew);
    report.rotation = quarter;
    report.skew = skew;
    report.width = aligned.width();
    report.height = aligned.height();
    report.to_original = Some(to_original);
    let ocr_img = prep::tonal(&aligned, &opts.prep, dpi, &mut report);
    drop(aligned);
    let input = work.join("page.png");
    write_png(&ocr_img, &input)?;
    drop(ocr_img);
    if cancel.load(Ordering::SeqCst) {
        return Err(Error::new("cancelled", "recognition was cancelled"));
    }
    stage("recognize");
    let run = RunOptions {
        langs: opts.langs.clone(),
        psm: opts.psm,
        dpi: dpi.round() as u32,
        timeout,
    };
    let (mut ocr, _) = engine::recognize(exe, &input, work, &run, cancel)?;
    if ocr.width == 0 {
        ocr.width = report.width;
        ocr.height = report.height;
    }
    Ok(PageOutcome { ocr, report, dpi })
}

pub fn load_source(path: &Path) -> Result<(Kind, Vec<u8>)> {
    pages::read_source(path)
}

pub fn validate_options(opts: &DocOptions, engine: &EngineInfo) -> Result<()> {
    if opts.langs.is_empty() {
        return Err(Error::required("langs"));
    }
    for l in &opts.langs {
        if !engine::valid_lang(l) {
            return Err(
                Error::invalid("langs", format!("invalid language {l}")).with("lang", l.clone())
            );
        }
        if engine.found && !engine.langs.contains(l) {
            return Err(
                Error::new("lang_missing", format!("language {l} is not installed"))
                    .with("lang", l.clone()),
            );
        }
    }
    if !matches!(opts.psm, 1 | 3 | 4 | 5 | 6 | 7 | 11 | 12 | 13) {
        return Err(Error::invalid("psm", "unsupported page segmentation mode"));
    }
    if let Some(d) = opts.dpi {
        if !(50..=2400).contains(&d) {
            return Err(Error::invalid("dpi", "DPI must be between 50 and 2400"));
        }
    }
    if opts.prep.rotate > 3 {
        return Err(Error::invalid("rotate", "rotation is 0 to 3 quarter turns"));
    }
    Ok(())
}

pub struct JobCtx<'a> {
    pub store: &'a Store,
    pub runner: &'a Runner,
    pub engine: &'a EngineInfo,
    pub settings: &'a Settings,
    pub tmp: &'a PathBuf,
}

pub fn run_document(ctx: &JobCtx, id: i64, progress: &dyn Fn(&Progress)) -> Result<String> {
    let doc = ctx.store.document(id)?;
    let started = Instant::now();
    let engine_name = format!(
        "tesseract {}",
        ctx.engine.version.clone().unwrap_or_default()
    );
    let set = |p: Option<Progress>| {
        if let Some(p) = &p {
            progress(p);
        }
        *ctx.runner.current.lock().unwrap_or_else(|e| e.into_inner()) = p;
    };
    let fail_doc = |status: &str, e: &Error| -> Result<String> {
        ctx.store.finish_doc(
            id,
            status,
            Some(e),
            &engine_name,
            started.elapsed().as_millis() as i64,
        )?;
        Ok(status.to_string())
    };
    let Some(exe) = ctx.engine.path.clone().filter(|_| ctx.engine.found) else {
        return fail_doc(
            "failed",
            &Error::new("engine_missing", "Tesseract was not found"),
        );
    };
    if let Err(e) = validate_options(&doc.options, ctx.engine) {
        return fail_doc("failed", &e);
    }
    let source = match load_source(Path::new(&doc.path)) {
        Ok(s) => s,
        Err(e) => return fail_doc("failed", &e),
    };
    let pages = ctx.store.pages(id)?;
    let total = pages.len();
    let mut prog = Progress {
        doc: id,
        name: doc.name.clone(),
        page: 0,
        pages: total,
        stage: "load",
        started: now_ms(),
        pages_done: 0,
    };
    let (mut ok, mut bad) = (0usize, 0usize);
    for p in &pages {
        if p.unsupported.is_some() {
            bad += 1;
            continue;
        }
        if ctx.runner.cancel.load(Ordering::SeqCst) {
            break;
        }
        prog.page = p.idx as usize;
        prog.stage = "load";
        set(Some(prog.clone()));
        ctx.store.page_running(id, p.idx)?;
        let t0 = Instant::now();
        let work = tempfile::Builder::new()
            .prefix("openocr-")
            .tempdir_in(ctx.tmp)
            .map_err(|e| Error::io(ctx.tmp, &e))?;
        let res = pages::load(source.0, &source.1, p.idx as usize).and_then(|pg| {
            let dpi = effective_dpi(pg.dpi.map(f64::from).or(p.dpi), &doc.options, ctx.settings);
            let stage = |s: &'static str| {
                let mut q = prog.clone();
                q.stage = s;
                set(Some(q));
            };
            process_page(
                Path::new(&exe),
                ctx.engine.osd,
                pg.image,
                dpi,
                &doc.options,
                Duration::from_secs(ctx.settings.page_timeout_s.max(5)),
                work.path(),
                &ctx.runner.cancel,
                &stage,
            )
        });
        drop(work);
        match res {
            Ok(out) => {
                ctx.store.page_done(
                    id,
                    p.idx,
                    &out.ocr,
                    &out.report,
                    ctx.settings.low_conf,
                    t0.elapsed().as_millis() as i64,
                    out.dpi as f64,
                )?;
                ok += 1;
                prog.pages_done += 1;
            }
            Err(e) if e.code == "cancelled" => {
                ctx.store.page_failed(id, p.idx, "cancelled", &e)?;
                break;
            }
            Err(e) => {
                ctx.store.page_failed(
                    id,
                    p.idx,
                    if e.code == "unsupported_page" {
                        "unsupported"
                    } else {
                        "failed"
                    },
                    &e,
                )?;
                bad += 1;
                if e.code == "engine_failed" && e.message.contains("could not be started") {
                    break;
                }
            }
        }
    }
    let cancelled = ctx.runner.cancel.load(Ordering::SeqCst);
    let ms = started.elapsed().as_millis() as i64;
    let status = if cancelled {
        "cancelled"
    } else if ok == 0 {
        "failed"
    } else if bad > 0 {
        "partial"
    } else {
        "done"
    };
    let err = match status {
        "cancelled" => Some(Error::new("cancelled", "recognition was cancelled")),
        "failed" => Some(Error::new(
            "no_page_recognised",
            "no page could be recognised",
        )),
        _ => None,
    };
    ctx.store
        .finish_doc(id, status, err.as_ref(), &engine_name, ms)?;
    set(None);
    Ok(status.to_string())
}

pub fn drain(ctx: &JobCtx, progress: &dyn Fn(&Progress)) -> Result<Vec<(i64, String)>> {
    let mut done = Vec::new();
    while let Some(id) = ctx.store.claim_next()? {
        ctx.runner.cancel.store(false, Ordering::SeqCst);
        *ctx.runner
            .cancel_doc
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(id);
        let r = run_document(ctx, id, progress);
        *ctx.runner
            .cancel_doc
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = None;
        *ctx.runner.current.lock().unwrap_or_else(|e| e.into_inner()) = None;
        ctx.runner.cancel.store(false, Ordering::SeqCst);
        match r {
            Ok(s) => done.push((id, s)),
            Err(e) => {
                let _ = ctx.store.finish_doc(id, "failed", Some(&e), "", 0);
                done.push((id, "failed".into()));
            }
        }
    }
    Ok(done)
}

pub fn cancel(runner: &Runner, store: &Store, id: i64) -> Result<&'static str> {
    if store.cancel_queued(id)? {
        return Ok("dequeued");
    }
    if *runner.cancel_doc.lock().unwrap_or_else(|e| e.into_inner()) == Some(id) {
        runner.cancel.store(true, Ordering::SeqCst);
        return Ok("cancelling");
    }
    store.document(id)?;
    Ok("not_running")
}

pub fn spawn_worker<F, M>(runner: Arc<Runner>, work: F, more: M)
where
    F: Fn() + Send + 'static,
    M: Fn() -> bool + Send + 'static,
{
    {
        let mut w = runner.worker.lock().unwrap_or_else(|e| e.into_inner());
        if *w {
            return;
        }
        *w = true;
    }
    std::thread::spawn(move || loop {
        work();
        let mut w = runner.worker.lock().unwrap_or_else(|e| e.into_inner());
        if !more() {
            *w = false;
            break;
        }
    });
}
