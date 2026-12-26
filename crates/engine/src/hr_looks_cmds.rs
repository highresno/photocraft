//! fork(pixel-effects): the commands of Progressive Blur, Tonal Contrast, Dither, Scanlines, Rim Light and
//! Volumetric Light (UPSTREAM.md › Light and retro effects), and Smart Glow (UPSTREAM.md › Smart
//! Glow), and Chromatic Aberration, Vignette, Film Grain, Glitch, VHS, Text Art and Depth Fog
//! (UPSTREAM.md › Camera and retro effects). They run through
//! [`crate::filters::run_filter`] like every filter, so they become live Effects.

use photocraft_algo::FilterParams;
use photocraft_algo::hr_looks::{Look, chroma, dither, fog, glitch, glow, grain, kit, progressive, rim, scanlines, tonal, vhs, vignette, volumetric};
use serde_json::Value;

use crate::commands::CommandSpec;

pub const PROGRESSIVE: &str = "filter.blur.hrProgressiveBlur";
pub const TONAL: &str = "filter.sharpen.hrTonalContrast";
pub const DITHER: &str = "filter.retro.hrDither";
pub const SCANLINES: &str = "filter.retro.hrScanlines";
pub const RIM: &str = "filter.render.hrRimLight";
pub const VOLUMETRIC: &str = "filter.render.hrVolumetricLight";
pub const GLOW: &str = "filter.stylize.hrSmartGlow";
// fork(pixel-effects): UPSTREAM.md › Camera and retro effects
pub const CHROMA: &str = "filter.camera.hrChromaticAberration";
pub const VIGNETTE: &str = "filter.camera.hrVignette";
pub const GRAIN: &str = "filter.camera.hrFilmGrain";
pub const GLITCH: &str = "filter.retro.hrGlitch";
pub const VHS: &str = "filter.retro.hrVhs";
pub const TEXT_ART: &str = "filter.retro.hrTextArt";
pub const FOG: &str = "filter.render.hrDepthFog";

/// Every command id here.
pub const IDS: [&str; 14] = [PROGRESSIVE, TONAL, DITHER, SCANLINES, RIM, VOLUMETRIC, GLOW, CHROMA, VIGNETTE, GRAIN, GLITCH, VHS, TEXT_ART, FOG];

/// The effects that can move by themselves in Animation mode (their `animate` switch).
pub const ANIMATED: [&str; 4] = [GRAIN, GLITCH, VHS, TEXT_ART];

/// The animation clock of `p`: its frame (`__hrFrame`, set from the timeline) times its speed.
fn time(p: &Value) -> f32 {
    // fork(pixel-effects): no `animate` = off, as the form shows it (Magnus 2026-12-19: Animate starts off).
    let animate = p.get("animate").and_then(Value::as_bool).unwrap_or(false);
    kit::clock(animate, f(p, "__hrFrame", 0.0), f(p, "animationSpeed", 100.0))
}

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
                // fork(pixel-effects): free Start and End on the image (UPSTREAM.md › Light effects review)
                points: ["startX", "startY", "endX", "endY"]
                    .iter()
                    .map(|k| p.get(*k).and_then(Value::as_f64).filter(|v| v.is_finite()).map(|v| v.clamp(-4.0, 5.0) as f32))
                    .collect::<Option<Vec<f32>>>()
                    .and_then(|v| <[f32; 4]>::try_from(v).ok()),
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
        CHROMA => {
            let d = chroma::Settings::default();
            Look::ChromaticAberration(chroma::Settings {
                kind: if s(p, "type", "lens") == "straight" { chroma::Kind::Straight } else { chroma::Kind::Lens },
                fringe: match s(p, "fringe", "redCyan") {
                    "blueYellow" => chroma::Fringe::BlueYellow,
                    "greenMagenta" => chroma::Fringe::GreenMagenta,
                    "spectrum" => chroma::Fringe::Spectrum,
                    _ => chroma::Fringe::RedCyan,
                },
                distance: f(p, "distance", d.distance),
                angle: f(p, "angle", d.angle),
                center_x: f(p, "centerX", d.center_x),
                center_y: f(p, "centerY", d.center_y),
                falloff: f(p, "falloff", d.falloff),
            })
        }
        VIGNETTE => {
            let d = vignette::Settings::default();
            Look::Vignette(vignette::Settings {
                style: if s(p, "style", "natural") == "color" { vignette::Style::Color } else { vignette::Style::Natural },
                amount: f(p, "amount", d.amount),
                size: f(p, "midpoint", d.size),
                roundness: f(p, "roundness", d.roundness),
                feather: f(p, "feather", d.feather),
                center_x: f(p, "centerX", d.center_x),
                center_y: f(p, "centerY", d.center_y),
                color: rgb(p, "color", d.color),
                highlights: f(p, "highlights", d.highlights),
            })
        }
        GRAIN => {
            let d = grain::Settings::default();
            Look::FilmGrain(grain::Settings {
                amount: f(p, "amount", d.amount),
                size: f(p, "grainSize", d.size),
                roughness: f(p, "roughness", d.roughness),
                color: f(p, "colorGrain", d.color),
                shadows: f(p, "shadows", d.shadows),
                highlights: f(p, "highlights", d.highlights),
                seed: f(p, "seed", d.seed),
                time: time(p),
            })
        }
        GLITCH => {
            let d = glitch::Settings::default();
            Look::Glitch(glitch::Settings {
                slices: f(p, "slices", d.slices),
                slice_height: f(p, "sliceHeight", d.slice_height),
                shift: f(p, "shift", d.shift),
                rgb_split: f(p, "rgbSplit", d.rgb_split),
                blocks: f(p, "blocks", d.blocks),
                block_size: f(p, "blockSize", d.block_size),
                jitter: f(p, "jitter", d.jitter),
                seed: f(p, "seed", d.seed),
                time: time(p),
            })
        }
        VHS => {
            let d = vhs::Settings::default();
            let b = |k: &str, v: bool| p.get(k).and_then(Value::as_bool).unwrap_or(v);
            Look::Vhs(vhs::Settings {
                mode: match s(p, "mode", "play") {
                    "pause" => vhs::Mode::Pause,
                    "fastForward" => vhs::Mode::FastForward,
                    _ => vhs::Mode::Play,
                },
                quality: match s(p, "tapeQuality", "SP") {
                    "LP" => vhs::Quality::Lp,
                    "EP" => vhs::Quality::Ep,
                    _ => vhs::Quality::Sp,
                },
                bleed: f(p, "bleed", d.bleed),
                color_delay: f(p, "colorDelay", d.color_delay),
                softness: f(p, "softness", d.softness),
                sharpen: f(p, "sharpen", d.sharpen),
                color_noise: f(p, "colorNoise", d.color_noise),
                fade: f(p, "fade", d.fade),
                noise: f(p, "noise", d.noise),
                dropouts: f(p, "dropouts", d.dropouts),
                wobble: f(p, "wobble", d.wobble),
                jitter: f(p, "jitter", d.jitter),
                interlace: b("interlace", d.interlace),
                tracking: f(p, "tracking", d.tracking),
                bands: f(p, "bands", d.bands),
                band_height: f(p, "bandHeight", d.band_height),
                band_position: f(p, "bandPosition", d.band_position),
                head_switching: f(p, "headSwitching", d.head_switching),
                switch_height: f(p, "switchHeight", d.switch_height),
                on_screen_text: b("onScreenText", d.on_screen_text),
                show_counter: b("showCounter", d.show_counter),
                show_date: b("showDate", d.show_date),
                date: s(p, "date", "").chars().take(40).collect(),
                clock: s(p, "clock", "").chars().take(40).collect(),
                text_size: f(p, "textSize", d.text_size),
                seed: f(p, "seed", d.seed),
                time: time(p),
            })
        }
        TEXT_ART => Look::TextArt(crate::cmd::hr_text_art::settings(p, time(p))),
        FOG => {
            let d = fog::Settings::default();
            Look::DepthFog(fog::Settings {
                source: if s(p, "depthFrom", "depthModel") == "gradient" { fog::Source::Gradient } else { fog::Source::DepthModel },
                density: f(p, "density", d.density),
                start: f(p, "start", d.start),
                end: f(p, "end", d.end),
                depth_contrast: f(p, "depthContrast", d.depth_contrast),
                color: rgb(p, "color", d.color),
                auto_color: p.get("autoColor").and_then(Value::as_bool).unwrap_or(d.auto_color),
                start_x: f(p, "startX", d.start_x),
                start_y: f(p, "startY", d.start_y),
                end_x: f(p, "endX", d.end_x),
                end_y: f(p, "endY", d.end_y),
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
            r##"{"angle":-180..180=-90,"start":0..100=30,"end":0..100=100,"radius":0..1000=30,"startX":json,"startY":json,"endX":json,"endY":json} (angle: the direction the blur grows toward; start/end: % along it; startX/startY/endX/endY: where it starts and is full, fractions of the bounds, used instead of angle/start/end when all four are given)"##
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
            r##"{"style":"atkinson|floydSteinberg|bayer2|bayer4|bayer8|halftoneDots|halftoneLines|halftoneDiamonds|patterns"="atkinson","pixelSize":1..32=2,"pixelShape":"square|dot"="square","cellSize":4..64=8,"levels":2..8=2,"colors":"blackWhite|twoColors|original"="blackWhite","dark":color=#000000,"light":color=#ffffff,"brightness":-100..100=0,"contrast":-100..100=0,"angle":-90..90=45} (cellSize: halftone cells in dithered pixels; angle: halftone screen)"##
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
        // fork(pixel-effects): UPSTREAM.md › Camera and retro effects. `preset` fills the fields in the app
        // (`hr_film::preset`); the engine reads only the fields.
        cmd!(
            CHROMA,
            "Chromatic Aberration…",
            ["Filter", "Camera"],
            r##"{"preset":"Default|Subtle Lens|Strong Lens|RGB Split|Prism"="Default","type":"lens|straight"="lens","fringe":"redCyan|blueYellow|greenMagenta|spectrum"="redCyan","distance":0..200=8,"falloff":0..100=50,"angle":-180..180=0,"centerX":0..1=0.5,"centerY":0..1=0.5} (lens: the colours drift apart away from the optical centre (centerX/centerY, fractions of the layer's area), distance px at the corners, falloff 100 = only the far edges; straight: one shift of distance px toward angle. spectrum spreads a rainbow)"##
        ),
        cmd!(
            VIGNETTE,
            "Vignette…",
            ["Filter", "Camera"],
            r##"{"preset":"Default|Soft|Dark Corners|Spotlight|White Fade"="Default","style":"natural|color"="natural","amount":-100..100=-50,"midpoint":0..100=50,"roundness":-100..100=0,"feather":0..100=50,"highlights":0..100=0,"color":color=#000000,"centerX":0..1=0.5,"centerY":0..1=0.5} (amount < 0 darkens the edges, > 0 lightens them. natural changes the exposure like a lens (highlights spares bright parts); color paints with color. midpoint: where the fall-off is half way (100 = only the corners); roundness 0 follows the picture's shape, 100 a circle, < 0 a rounded rectangle)"##
        ),
        cmd!(
            GRAIN,
            "Film Grain…",
            ["Filter", "Camera"],
            r##"{"preset":"Default|35mm|16mm|Super 8|Fine Color"="Default","amount":0..100=25,"grainSize":0..100=25,"roughness":0..100=50,"colorGrain":0..100=0,"shadows":0..100=60,"highlights":0..100=30,"seed":int=1,"animate":bool=false,"animationSpeed":0..100=100} (grain strongest in the midtones; shadows/highlights: how much they get. colorGrain 0 = mono. animate: new grain every frame in Animation mode, animationSpeed 100 = every frame)"##
        ),
        cmd!(
            GLITCH,
            "Glitch…",
            ["Filter", "Retro"],
            r##"{"preset":"Default|Subtle|Heavy|Data Mosh|Scan Error"="Default","slices":0..100=40,"sliceHeight":1..400=24,"shift":0..1000=40,"rgbSplit":0..200=6,"blocks":0..100=20,"blockSize":4..512=32,"jitter":0..100=0,"seed":int=1,"animate":bool=false,"animationSpeed":0..100=100} (each part is off at 0: slices = share of row bands pushed sideways up to shift px; rgbSplit px; blocks = share of broken blocks; jitter shakes every row. seed picks another glitch; animate: a new one every frame in Animation mode)"##
        ),
        cmd!(
            VHS,
            "VHS…",
            ["Filter", "Retro"],
            r##"{"preset":"Default|Clean|Home Video|Worn|Fast Forward|Paused|Broken"="Default","mode":"play|pause|fastForward"="play","tapeQuality":"SP|LP|EP"="SP","bleed":0..100=40,"colorDelay":0..100=30,"softness":0..100=40,"sharpen":0..100=40,"colorNoise":0..100=20,"fade":0..100=30,"noise":0..100=25,"dropouts":0..100=15,"wobble":0..100=20,"jitter":0..100=10,"interlace":bool=false,"tracking":0..100=40,"bands":0..5=1,"bandHeight":0..100=30,"bandPosition":0..1=0.8,"headSwitching":0..100=50,"switchHeight":0..100=30,"onScreenText":bool=false,"showCounter":bool=true,"showDate":bool=true,"date":text,"clock":text,"textSize":1..100=40,"seed":int=1,"animate":bool=false,"animationSpeed":0..100=100} (old video tape. mode: play, pause (noise bars, one field shown twice) or fastForward (many thin rolling bands). tapeQuality: SP/LP/EP, slower tape = softer and noisier. Signal: bleed = colour blurred sideways, colorDelay = colour lagging right, softness, sharpen = the tape's halo at edges, colorNoise, fade. Tape: noise = grain and snow streaks, dropouts = long white lines, wobble = rows waver, jitter = the frame hops, interlace. Tracking: 0–5 bands of torn rows and snow, the first at bandPosition (0–1 down the picture), the others where seed puts them; animated they roll. headSwitching: the ragged bottom strip, switchHeight its height. onScreenText: status (PLAY/PAUSE/FF) and tape speed top left, counter top right, clock and date bottom left (empty = AM 12:00 and JAN. 01 1996). animate: everything moves every frame in Animation mode)"##
        ),
        cmd!(
            TEXT_ART,
            "Text Art…",
            ["Filter", "Retro"],
            r##"{"preset":"Default|Code Rain|Terminal|Blocks"="Default","type":"ascii|codeRain|blocks|custom"="ascii","characters":text,"cellSize":4..256=12,"colors":"original|oneColor|green"="original","color":color=#ffffff,"background":color=#000000,"brightness":-100..100=0,"contrast":-100..100=0,"invert":bool=false,"trails":0..100=60,"seed":int=1,"animate":bool=false,"animationSpeed":0..100=100} (the picture drawn in characters; cellSize = row height px. ascii: denser characters for brighter cells (the characters typed, when any); codeRain: falling streams of digits and kana (trails: how much the streams decide what shows); blocks: shade blocks; custom: your own characters, sorted by ink)"##
        ),
        cmd!(
            FOG,
            "Depth Fog…",
            ["Filter", "Render"],
            r##"{"preset":"Default|Morning Mist|Haze|Thick Fog"="Default","depthFrom":"depthModel|gradient"="depthModel","density":0..100=60,"start":0..100=20,"end":0..100=100,"depthContrast":0..100=0,"autoColor":bool=true,"color":color=#ccd6e0,"startX":0..1=0.5,"startY":0..1=1,"endX":0..1=0.5,"endY":0..1=0.3} (fog thickening with distance. depthModel: distance from the depth model (Depth Anything), or the gradient when it isn't downloaded; gradient: from the near end (startX/startY) to the far end (endX/endY), fractions of the layer's area. start/end: % of the distance where fog begins and is full. autoColor takes the colour from the farthest parts of the picture)"##
        ),
    ];
    v.extend(crate::hr_light_cmds::specs()); // fork(pixel-effects): UPSTREAM.md › Light Leak, Bokeh and Dust
    v.extend(crate::hr_noise_cmds::specs()); // fork(pixel-effects): UPSTREAM.md › Fractal Noise
    v.extend(crate::hr_extrude_cmds::specs()); // fork(pixel-effects): UPSTREAM.md › Extrude
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An effect added from the menu stores no `animate`: it stays still, as its unchecked box
    /// says; only an explicit true moves it (Magnus 2026-12-19).
    #[test]
    fn animate_is_off_unless_switched_on() {
        assert_eq!(time(&serde_json::json!({"__hrFrame": 12})), 0.0);
        assert_eq!(time(&serde_json::json!({"__hrFrame": 12, "animate": false})), 0.0);
        assert!(time(&serde_json::json!({"__hrFrame": 12, "animate": true})) > 0.0);
    }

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
