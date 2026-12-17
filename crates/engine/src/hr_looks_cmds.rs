//! fork(pixel-effects): the commands of Progressive Blur, Tonal Contrast, Dither, Scanlines, Rim Light and
//! Volumetric Light (UPSTREAM.md › Light and retro effects), and Smart Glow (UPSTREAM.md › Smart
//! Glow). They run through
//! [`crate::filters::run_filter`] like every filter, so they become live Effects.

use photocraft_algo::FilterParams;
use photocraft_algo::hr_looks::{Look, dither, glow, progressive, rim, scanlines, tonal, volumetric};
use serde_json::Value;

use crate::commands::CommandSpec;

pub const PROGRESSIVE: &str = "filter.blur.hrProgressiveBlur";
pub const TONAL: &str = "filter.sharpen.hrTonalContrast";
pub const DITHER: &str = "filter.retro.hrDither";
pub const SCANLINES: &str = "filter.retro.hrScanlines";
pub const RIM: &str = "filter.render.hrRimLight";
pub const VOLUMETRIC: &str = "filter.render.hrVolumetricLight";
pub const GLOW: &str = "filter.stylize.hrSmartGlow";

/// Every command id here.
pub const IDS: [&str; 7] = [PROGRESSIVE, TONAL, DITHER, SCANLINES, RIM, VOLUMETRIC, GLOW];

fn f(p: &Value, k: &str, d: f32) -> f32 {
    p.get(k).and_then(Value::as_f64).map_or(d, |v| v as f32)
}

fn s<'a>(p: &'a Value, k: &str, d: &'a str) -> &'a str {
    p.get(k).and_then(Value::as_str).unwrap_or(d)
}

/// `[r, g, b]` (0–1) or `#rrggbb`.
fn rgb(p: &Value, k: &str, d: [f32; 3]) -> [f32; 3] {
    match p.get(k) {
        Some(Value::Array(a)) if a.len() >= 3 => std::array::from_fn(|j| a.get(j).and_then(Value::as_f64).map_or(d[j], |v| v as f32)),
        Some(Value::String(h)) if h.len() == 7 && h.starts_with('#') => {
            let ch = |j: usize| h.get(j..j + 2).and_then(|s| u8::from_str_radix(s, 16).ok()).map_or(0.0, |v| f32::from(v) / 255.0);
            [ch(1), ch(3), ch(5)]
        }
        _ => d,
    }
}

fn colors(p: &Value, d: dither::Colors) -> dither::Colors {
    match p.get("colors").and_then(Value::as_str) {
        Some("blackWhite") => dither::Colors::BlackWhite,
        Some("twoColors") => dither::Colors::TwoColors,
        Some("original") => dither::Colors::Original,
        _ => d,
    }
}

/// The filter params for one of our ids, `None` for any other id.
pub(crate) fn params_for(id: &str, p: &Value) -> Option<FilterParams> {
    let look = match id {
        PROGRESSIVE => {
            let d = progressive::Settings::default();
            Look::ProgressiveBlur(progressive::Settings {
                angle: f(p, "angle", d.angle),
                start: f(p, "start", d.start),
                end: f(p, "end", d.end),
                radius: f(p, "radius", d.radius),
            })
        }
        TONAL => {
            let d = tonal::Settings::default();
            Look::TonalContrast(tonal::Settings {
                shadows: f(p, "shadows", d.shadows),
                midtones: f(p, "midtones", d.midtones),
                highlights: f(p, "highlights", d.highlights),
                radius: f(p, "radius", d.radius),
            })
        }
        DITHER => {
            use dither::{Shape, Style};
            let d = dither::Settings::default();
            Look::Dither(dither::Settings {
                style: match s(p, "style", "atkinson") {
                    "floydSteinberg" => Style::FloydSteinberg,
                    "bayer2" => Style::Bayer2,
                    "bayer4" => Style::Bayer4,
                    "bayer8" => Style::Bayer8,
                    "halftoneDots" => Style::HalftoneDots,
                    "halftoneLines" => Style::HalftoneLines,
                    "halftoneDiamonds" => Style::HalftoneDiamonds,
                    "patterns" => Style::Patterns,
                    "ascii" => Style::Ascii,
                    _ => Style::Atkinson,
                },
                pixel_size: f(p, "pixelSize", d.pixel_size),
                pixel_shape: if s(p, "pixelShape", "square") == "dot" { Shape::Dot } else { Shape::Square },
                cell_size: f(p, "cellSize", d.cell_size),
                levels: f(p, "levels", d.levels),
                colors: colors(p, d.colors),
                dark: rgb(p, "dark", d.dark),
                light: rgb(p, "light", d.light),
                brightness: f(p, "brightness", 0.0),
                contrast: f(p, "contrast", 0.0),
                angle: f(p, "angle", d.angle),
                guide: Default::default(),
            })
        }
        SCANLINES => {
            let d = scanlines::Settings::default();
            Look::Scanlines(scanlines::Settings {
                line_spacing: f(p, "lineSpacing", d.line_spacing),
                thickness: f(p, "thickness", d.thickness),
                glow: f(p, "glow", d.glow),
                dots: f(p, "dots", d.dots),
                wobble: f(p, "wobble", d.wobble),
                displace: f(p, "displace", d.displace),
                smoothness: f(p, "smoothness", d.smoothness),
                threshold: f(p, "threshold", d.threshold),
                split: f(p, "split", d.split),
                density: f(p, "density", d.density),
                contrast: f(p, "contrast", d.contrast),
                black_level: f(p, "blackLevel", d.black_level),
                colors: colors(p, d.colors),
                dark: rgb(p, "dark", d.dark),
                light: rgb(p, "light", d.light),
            })
        }
        RIM => {
            let d = rim::Settings::default();
            let lamp = |sfx: &str, angle: f32, color: [f32; 3], intensity: f32| rim::Lamp {
                angle: f(p, &format!("angle{sfx}"), angle),
                color: rgb(p, &format!("color{sfx}"), color),
                intensity: f(p, &format!("intensity{sfx}"), intensity),
            };
            Look::RimLight(rim::Settings {
                lamps: vec![lamp("", 135.0, [1.0, 0.85, 0.6], 100.0), lamp("2", 45.0, [0.55, 0.7, 1.0], 0.0), lamp("3", -90.0, [1.0, 0.4, 0.7], 0.0)],
                width: f(p, "width", d.width),
                glow: f(p, "glow", d.glow),
                softness: f(p, "softness", d.softness),
                guide: Default::default(),
            })
        }
        VOLUMETRIC => {
            let d = volumetric::Settings::default();
            Look::VolumetricLight(volumetric::Settings {
                center_x: f(p, "centerX", d.center_x),
                center_y: f(p, "centerY", d.center_y),
                color: rgb(p, "color", d.color),
                intensity: f(p, "intensity", d.intensity),
                length: f(p, "length", d.length),
                haze: f(p, "haze", d.haze),
                size: f(p, "size", d.size),
                shafts: f(p, "shafts", d.shafts),
                distance: f(p, "distance", d.distance),
                depth_contrast: f(p, "depthContrast", d.depth_contrast),
                keep_subject_clear: p.get("keepSubjectClear").and_then(Value::as_bool).unwrap_or(d.keep_subject_clear),
                guide: Default::default(),
            })
        }
        GLOW => {
            let d = glow::Settings::default();
            Look::SmartGlow(glow::Settings {
                style: match s(p, "style", "bloom") {
                    "fogGlow" => glow::Style::FogGlow,
                    "streaks" => glow::Style::Streaks,
                    "diffusion" => glow::Style::Diffusion,
                    "filmHalo" => glow::Style::Halo,
                    _ => glow::Style::Bloom,
                },
                source: if s(p, "glowFrom", "brightAreas") == "wholeLayer" { glow::Source::Shape } else { glow::Source::Bright },
                threshold: f(p, "threshold", d.threshold),
                softness: f(p, "softness", d.softness),
                size: f(p, "size", d.size),
                strength: f(p, "strength", d.strength),
                color: rgb(p, "color", d.color),
                tint: f(p, "tint", d.tint),
                over_shape: p.get("lightOverShape").and_then(Value::as_bool).unwrap_or(d.over_shape),
                rays: f(p, "rays", d.rays),
                angle: f(p, "angle", d.angle),
                guide: Default::default(),
            })
        }
        _ => return None,
    };
    Some(FilterParams::HrLook(look))
}

macro_rules! cmd {
    ($id:expr, $label:literal, [$($m:literal),*], $params:literal) => {
        CommandSpec {
            id: $id,
            label: $label,
            menu: &[$($m),*],
            shortcut: None,
            params: $params,
            enabled: crate::filters::has_filterable_layer,
            run: |s, p| crate::filters::run_filter(s, $id, p),
            journal: true,
        }
    };
}

pub fn specs() -> Vec<CommandSpec> {
    let mut v = vec![
        cmd!(
            PROGRESSIVE,
            "Progressive Blur…",
            ["Filter", "Blur"],
            r##"{"angle":-180..180=-90,"start":0..100=30,"end":0..100=100,"radius":0..1000=30} (angle: the direction the blur grows toward; start/end: % along it)"##
        ),
        cmd!(
            TONAL,
            "Tonal Contrast…",
            ["Filter", "Sharpen"],
            r##"{"shadows":-100..100=40,"midtones":-100..100=30,"highlights":-100..100=20,"radius":1..200=20}"##
        ),
        cmd!(
            DITHER,
            "Dither…",
            ["Filter", "Retro"],
            r##"{"style":"atkinson|floydSteinberg|bayer2|bayer4|bayer8|halftoneDots|halftoneLines|halftoneDiamonds|patterns|ascii"="atkinson","pixelSize":1..32=2,"pixelShape":"square|dot"="square","cellSize":4..64=8,"levels":2..8=2,"colors":"blackWhite|twoColors|original"="blackWhite","dark":color=#000000,"light":color=#ffffff,"brightness":-100..100=0,"contrast":-100..100=0,"angle":-90..90=45} (cellSize: halftone cells in dithered pixels, ASCII line height in pixels; angle: halftone screen)"##
        ),
        cmd!(
            SCANLINES,
            "Scanlines…",
            ["Filter", "Retro"],
            r##"{"lineSpacing":2..32=4,"thickness":5..100=70,"glow":0..100=0,"dots":0..100=0,"wobble":0..64=0,"displace":-100..100=0,"smoothness":0..100=50,"threshold":0..100=0,"split":0..16=0,"density":-100..100=0,"contrast":-100..100=0,"blackLevel":0..100=0,"colors":"original|blackWhite|twoColors"="original","dark":color=#000000,"light":color=#ffffff}"##
        ),
        cmd!(
            RIM,
            "Rim Light…",
            ["Filter", "Render"],
            r##"{"angle":-180..180=135,"color":color=#ffd999,"intensity":0..200=100,"angle2":-180..180=45,"color2":color=#8cb3ff,"intensity2":0..200=0,"angle3":-180..180=-90,"color3":color=#ff66b3,"intensity3":0..200=0,"width":1..400=12,"glow":0..100=40,"softness":0..100=30} (up to three lights behind the subject; the subject is a cut-out layer's shape, else the Select Subject model)"##
        ),
        cmd!(
            VOLUMETRIC,
            "Volumetric Light…",
            ["Filter", "Render"],
            r##"{"centerX":0..1=0.5,"centerY":0..1=0.2,"color":color=#ffdbad,"intensity":0..100=30,"length":0..100=40,"haze":0..100=60,"size":0..100=20,"shafts":0..100=0,"distance":0..100=30,"depthContrast":0..100=0,"keepSubjectClear":bool=true} (centre: fractions of the canvas; haze follows the depth model when it is downloaded)"##
        ),
        cmd!(
            GLOW,
            "Glow…",
            ["Filter", "Stylize"],
            r##"{"style":"bloom|fogGlow|streaks|diffusion|filmHalo"="bloom","glowFrom":"brightAreas|wholeLayer"="brightAreas","threshold":0..100=85,"softness":0..100=50,"size":1..500=60,"strength":0..400=100,"rays":2..16=4,"angle":-180..180=45,"color":color=#ffb873,"tint":0..100=0,"lightOverShape":bool=true} (light from an emissive surface, like a 3D compositor. style: bloom = hot near the source, fading wide; fogGlow = a wider, foggy haze; streaks = rays out of every bright point (rays 2 = one line, 4 = a cross, 6 or 8 = a star; angle turns them; size = ray length); diffusion = a soft mist over the whole picture, its bright parts most, screened (never burns to white; no glowFrom or threshold); filmHalo = film halation, a red-orange halo round the highlights (always from bright areas; tint moves it toward color). glowFrom: brightAreas = only parts brighter than threshold (photos), wholeLayer = every pixel of the layer glows (neon type, lit shapes). strength 100 = a natural glow; past that the core runs to white. tint mixes the light from the source's own colour toward color. lightOverShape (whole layer only) false glows only round the shape, behind it)"##
        ),
    ];
    v.extend(crate::hr_light_cmds::specs()); // fork(pixel-effects): UPSTREAM.md › Light Leak, Bokeh and Dust
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_command_builds_its_look_from_empty_and_hostile_params() {
        for id in IDS {
            assert!(params_for(id, &Value::Null).is_some(), "{id}");
            let hostile = serde_json::json!({"radius": f64::MAX, "pixelSize": -5, "style": 3, "color": "#zz", "lineSpacing": "x", "centerX": 1e30});
            assert!(params_for(id, &hostile).is_some(), "{id}");
        }
        assert!(params_for("filter.blur.gaussianBlur", &Value::Null).is_none());
    }
}
