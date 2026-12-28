//! fork(ai-upscale): a whole document enlarged for AI Upscale. It is resized like Image Size, so type,
//! shapes, Vector layers, effects and guides are drawn again at the new size; only pictures and
//! masks go through the AI model:
//!
//! - a pixel layer's pixels, or its kept original when it was transformed (`hr_xform`), so the
//!   model never sees a picture that was already resampled. An original with pixels enough for
//!   the new size is only drawn again.
//! - the pictures inside a Smart Object, by enlarging its contents the same way (every copy that
//!   shares them follows). Linked files, and warped or distorted Smart Objects, are drawn from
//!   their contents as Image Size does, and counted in [`Report::plain`].

use std::collections::HashMap;

use photocraft_algo::resample::Resample;
use photocraft_algo::transform::{Homography, Interp, warp_surface_with};
use photocraft_doc::{Document, Layer, LayerContent, LayerId, SmartContentsId, SmartObject, SmartSource, hr_effect_layer, hr_pose};
use photocraft_geom::Affine;
use photocraft_raster::{Interrupt, Surface};

use super::hr_upscale_pixels::{Tools, mask, picture, supported, work};
use crate::image_cmds::{check_resample_budget, for_each_layer, resample_doc};
use crate::smart_cmds;
use crate::{EngineError, Result};

/// How deep Smart Objects inside Smart Objects are enlarged.
const MAX_DEPTH: usize = 3;
/// An enlargement below this needs no new detail.
const ENOUGH: f64 = 1.05;

/// What was enlarged.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Report {
    /// Pictures redrawn by the model.
    pub pictures: usize,
    /// Pictures the model couldn't take, enlarged plainly.
    pub plain: usize,
}

/// How much the model enlarges a picture that has to grow `need` times; `None`: it has the pixels.
fn factor(need: f64) -> Option<usize> {
    if !need.is_finite() || need <= ENOUGH {
        None
    } else if need <= 2.1 {
        Some(2)
    } else {
        Some(4)
    }
}

fn map_scale(a: &Affine) -> f64 {
    a.determinant().abs().sqrt()
}

/// The even map of a kept original (no perspective).
fn even(map: &[f64; 9]) -> Option<Affine> {
    let near = |v: f64, to: f64| (v - to).abs() < 1e-9;
    (near(map[6], 0.0) && near(map[7], 0.0) && near(map[8], 1.0)).then_some(Affine { m: [map[0], map[3], map[1], map[4], map[2], map[5]] })
}

/// A pixel layer: which of its pixels the model gets.
enum Source {
    /// What it shows, enlarged by the document's factor.
    Shown,
    /// Its kept original, enlarged this many times (`None`: it has the pixels already).
    Original(Option<usize>),
}

fn source_of(l: &Layer, scale: usize) -> Source {
    match l.hr_xform.as_deref().and_then(|x| even(&x.map)) {
        Some(a) if a.determinant().abs() > 1e-12 => Source::Original(factor(map_scale(&a) * scale as f64)),
        _ => Source::Shown,
    }
}

/// A Smart Object's contents as a document of ours with pictures in it, and how much they grow.
struct Contents {
    file_name: String,
    doc: Document,
    grow: usize,
}

/// Why a Smart Object's contents stay as they are.
enum Leave {
    /// Nothing in it needs the model.
    Fine,
    /// The model can't take it.
    Plain,
}

fn has_pictures(layers: &[Layer], depth: usize) -> bool {
    depth < 64
        && layers.iter().any(|l| match &l.content {
            LayerContent::Raster(s) => !s.content_bounds().is_empty(),
            LayerContent::Smart(sm) => !hr_effect_layer::is_effect(sm),
            _ => l.children().is_some_and(|c| has_pictures(c, depth + 1)),
        })
}

fn contents(doc: &Document, sm: &SmartObject, need: f64) -> std::result::Result<Contents, Leave> {
    let grow = factor(need).ok_or(Leave::Fine)?;
    let embedded = match &sm.source {
        SmartSource::Embedded { file_name, bytes } => Some((file_name.clone(), bytes.clone())),
        SmartSource::Linked { path } => photocraft_io::linked::find_linked_file(&doc.metadata, path).map(|f| (f.file_name, std::sync::Arc::new(f.bytes))),
    };
    let (file_name, bytes) = embedded.ok_or(Leave::Plain)?;
    if sm.vector_preview.is_some() || photocraft_io::svg::is_svg(&bytes) {
        return Err(Leave::Fine);
    }
    let inner = smart_cmds::decode_source(&file_name, &bytes).map_err(|_| Leave::Plain)?;
    if !has_pictures(&inner.layers, 0) {
        return Err(Leave::Fine);
    }
    let (w, h) = grown(&inner, grow).ok_or(Leave::Plain)?;
    if !supported(&inner.pixel_format()) || check_resample_budget("", &inner, w, h, "").is_err() {
        return Err(Leave::Plain);
    }
    Ok(Contents { file_name, doc: inner, grow })
}

/// `doc`'s size enlarged.
pub(crate) fn grown(doc: &Document, scale: usize) -> Option<(u32, u32)> {
    let k = u32::try_from(scale).ok()?;
    let side = |v: u32| v.checked_mul(k).filter(|v| *v <= 300_000);
    Some((side(doc.size.width)?, side(doc.size.height)?))
}

/// The Smart Objects of `doc` whose contents are to be enlarged. Copies that share contents grow by
/// what the largest of them needs.
fn plan_smart(doc: &mut Document, scale: usize, report: &mut Report) -> HashMap<SmartContentsId, Contents> {
    let mut needs: HashMap<SmartContentsId, (f64, Vec<LayerId>)> = HashMap::new();
    for_each_layer(&mut doc.layers, &mut |l| {
        if let LayerContent::Smart(sm) = &l.content
            && !hr_effect_layer::is_effect(sm)
        {
            let e = needs.entry(sm.contents_id).or_default();
            e.0 = e.0.max(map_scale(&sm.transform) * scale as f64);
            e.1.push(l.id);
        }
    });
    let mut out = HashMap::new();
    for (id, (need, layers)) in needs {
        let copies: Vec<&SmartObject> = layers
            .iter()
            .filter_map(|l| match doc.layer(*l).map(|l| &l.content) {
                Some(LayerContent::Smart(sm)) => Some(sm),
                _ => None,
            })
            .collect();
        // One copy whose placement can't follow (it is warped, say) keeps them all as they are.
        let fixed = copies.iter().any(|sm| sm.warp.is_some() || sm.perspective.is_some() || sm.stack_mode.is_some());
        match copies.first().map(|sm| contents(doc, sm, need)) {
            Some(Ok(c)) if !fixed => {
                out.insert(id, c);
            }
            Some(Ok(_) | Err(Leave::Plain)) => report.plain += 1,
            Some(Err(Leave::Fine)) | None => {}
        }
    }
    out
}

/// Pixels the model has to go through for `doc`.
fn work_in(doc: &mut Document, smart: &HashMap<SmartContentsId, Contents>, scale: usize, masks: bool) -> f64 {
    let mut sum = 0.0;
    for_each_layer(&mut doc.layers, &mut |l| {
        if masks && let Some(m) = &l.mask {
            sum += work(&m.surface);
        }
        if let LayerContent::Raster(s) = &l.content {
            sum += match (source_of(l, scale), l.hr_xform.as_deref()) {
                (Source::Original(Some(_)), Some(x)) => work(&x.source),
                (Source::Original(None), _) => 0.0,
                _ => work(s),
            };
        }
    });
    for c in smart.values() {
        // What is inside a Smart Object inside is found when it is its turn.
        for_each_layer(&mut c.doc.clone().layers, &mut |l| {
            if let LayerContent::Raster(s) = &l.content {
                sum += work(s);
            }
        });
    }
    sum
}

/// `doc` enlarged `scale` times (2 or 4).
pub(crate) fn enlarge(doc: &mut Document, scale: usize, tools: &mut Tools<'_>) -> Result<Report> {
    enlarge_in(doc, scale, tools, 0)
}

fn enlarge_in(doc: &mut Document, scale: usize, tools: &mut Tools<'_>, depth: usize) -> Result<Report> {
    let (w, h) = grown(doc, scale).ok_or_else(|| EngineError::Other("the enlarged image would be too large".into()))?;
    let canvas = doc.bounds();
    let mut report = Report::default();
    for_each_layer(&mut doc.layers, &mut crate::hr_xform::reconcile);

    // The contents of Smart Objects, before the resize draws them at the new size.
    let smart = if depth < MAX_DEPTH { plan_smart(doc, scale, &mut report) } else { HashMap::new() };
    if depth == 0 {
        tools.total = work_in(doc, &smart, scale, tools.plane.is_some());
    }
    for (id, mut c) in smart {
        let inside = enlarge_in(&mut c.doc, c.grow, tools, depth + 1)?;
        draw_effects(&mut c.doc);
        tools.ctx.check()?;
        report.pictures += inside.pictures;
        report.plain += inside.plain;
        let source = SmartSource::Embedded { file_name: c.file_name, bytes: std::sync::Arc::new(smart_cmds::encode_source(&c.doc)?) };
        let shrink = Affine::scale(1.0 / c.grow as f64);
        for_each_layer(&mut doc.layers, &mut |l| {
            if let LayerContent::Smart(sm) = &mut l.content
                && sm.contents_id == id
            {
                sm.source = source.clone();
                sm.transform = sm.transform.mul(&shrink);
                smart_cmds::detach_psd(l);
            }
        });
    }

    // Pictures and masks, from the pixels before the resize.
    let mut pixels: Vec<(LayerId, Option<Surface>)> = Vec::new();
    let mut masks: Vec<(LayerId, Surface)> = Vec::new();
    let mut failed = None;
    for_each_layer(&mut doc.layers, &mut |l| {
        if failed.is_none()
            && let Err(e) = enlarge_layer(l, canvas, scale, tools, &mut report, &mut pixels, &mut masks)
        {
            failed = Some(e);
        }
    });
    if let Some(e) = failed {
        return Err(e);
    }

    resample_doc(doc, "image.aiUpscale", w, h, Resample::PreserveDetails)?;

    for (id, new) in pixels {
        let Some(l) = doc.layer_mut(id) else { continue };
        let shown = match new {
            Some(s) => {
                l.hr_xform = None;
                Some(s)
            }
            // Drawn from the original through its map, which the resize has scaled.
            None => match l.hr_xform.as_deref() {
                Some(x) => warp_surface_with(&x.source, x.source.content_bounds(), &Homography(x.map), Interp::Bicubic, &Interrupt::NONE)
                    .map_err(|e| EngineError::Other(format!("not enough memory for the enlarged picture: {e}")))?,
                None => None,
            },
        };
        if let (Some(shown), LayerContent::Raster(s)) = (shown, &mut l.content) {
            *s = shown;
            if let Some(x) = l.hr_xform.as_deref_mut() {
                x.rendered = s.clone();
            }
        }
    }
    for (id, new) in masks {
        if let Some(m) = doc.layer_mut(id).and_then(|l| l.mask.as_mut()) {
            m.surface = new;
        }
    }
    Ok(report)
}

/// Renders the live effects of a Smart Object's contents on their new pixels, bottom to top (the open
/// document's own follow after the edit). One that can't render keeps its enlarged look.
fn draw_effects(doc: &mut Document) {
    let ids: Vec<LayerId> =
        doc.walk().into_iter().filter(|(_, _, l)| l.effects.live.is_some() || hr_effect_layer::is_effect_layer(l)).map(|(_, _, l)| l.id).collect();
    for id in ids {
        let _ = smart_cmds::refresh(doc, id);
    }
}

/// Runs the model on a layer's picture and mask. `pixels` gets the enlarged picture, or `None` for
/// one that is drawn again from its original.
fn enlarge_layer(
    l: &mut Layer,
    canvas: photocraft_geom::Rect,
    scale: usize,
    tools: &Tools<'_>,
    report: &mut Report,
    pixels: &mut Vec<(LayerId, Option<Surface>)>,
    masks: &mut Vec<(LayerId, Surface)>,
) -> Result<()> {
    if let Some(m) = &l.mask
        && let Some(new) = mask(&m.surface, canvas, scale, tools)?
    {
        masks.push((l.id, new));
    }
    let source = source_of(l, scale);
    let LayerContent::Raster(shown) = &l.content else { return Ok(()) };
    if shown.content_bounds().is_empty() {
        return Ok(());
    }
    match (source, l.hr_xform.as_deref_mut()) {
        (Source::Original(grow), Some(x)) => {
            if let Some(k) = grow {
                // The original's own frame: it touches no canvas edge.
                let edge = x.source.content_bounds();
                x.source = picture(&x.source, edge, k, tools)?;
                let s = 1.0 / k as f64;
                x.map = Homography(x.map).mul(&Homography([s, 0.0, 0.0, 0.0, s, 0.0, 0.0, 0.0, 1.0])).0;
                report.pictures += 1;
                if let Some(p) = hr_pose::pivot(l) {
                    hr_pose::set_pivot(l, p.map(|v| v * k as f64));
                }
            }
            pixels.push((l.id, None));
        }
        _ => {
            pixels.push((l.id, Some(picture(shown, canvas, scale, tools)?)));
            report.pictures += 1;
        }
    }
    Ok(())
}
