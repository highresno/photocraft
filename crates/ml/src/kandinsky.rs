//! fork(ai-upscale): AI Upscale's Creative model, Kandinsky ImageSR 2.0 4B (MIT, 8-bit weights, with the
//! FLUX.1 VAE, Apache-2.0; about 4.3 GB), which adds believable detail; `creativity` 0–8 says how
//! freely.
//!
//! It runs through stable-diffusion.cpp, the runtime Generative Fill uses. The tiles are cut here and
//! written as pictures to a temporary folder, the script `kandinsky.dgl` redraws them all in one run
//! (so the model loads once), and they are joined here (`tiles.rs`), each with the original's
//! colours. No limit on the image's size comes from the runtime this way.

use std::path::Path;
use std::process::Command;

use crate::genfill::{self, RunLog, Steps, TempDir, read_png, to8, write_png};
use crate::native::fail;
use crate::packs::{File, Pack, Runtime, sd_cli};
use crate::tiles::{Grid, Px, Tile, match_colours};
use crate::{Error, Image, MAX_CREATIVITY};

pub(crate) const FILES: [File; 2] = [
    (
        "Kandinsky-ImageSR-2.0-INT8-ConvRot.safetensors",
        "https://huggingface.co/kandinskylab/Kandinsky-ImageSR-2.0-INT8-ConvRot/resolve/5e70a96166b13154cad9f773d1fc3d66a27f3946/Kandinsky-ImageSR-2.0-INT8-ConvRot.safetensors",
        4_002_479_920,
        "0235bdb16fa3c6c1169975b247f70f52127ceecae76b58399955a2172ddaf084",
    ),
    (
        "flux1-vae.safetensors",
        "https://huggingface.co/Comfy-Org/Z-Image-Turbo/resolve/6fc90a3b1b653e935a0d175e260736de25b84df5/split_files/vae/ae.safetensors",
        335_304_388,
        "afc8e28272cd15db3919bacdb6918ce9c1ed22e96cb12c4d5ed0fba823529e38",
    ),
];
pub(crate) static PACK: Pack = Pack::new("kandinsky-imagesr-2.0", &FILES, Runtime::Scripts);

const SCRIPT: &str = include_str!("kandinsky.dgl");
/// The model's fixed picture side.
const SIDE: usize = 1024;

fn name(kind: &str, i: usize) -> String {
    format!("{kind}_{i:05}.png")
}

/// The script with its `var` block filled in (JSON strings are DGL strings).
fn script(dit: &Path, vae: &Path, scale: usize, creativity: u32, seed: u64, tiles: &[usize]) -> String {
    let text = |s: &str| serde_json::Value::from(s).to_string();
    let list: Vec<String> = tiles.iter().map(|i| format!("{{input = {}, output = {}}}", text(&name("in", *i)), text(&name("out", *i)))).collect();
    let vars = format!(
        "    dit_path = {}\n    vae_path = {}\n    upscale_factor = {scale}\n    creativity = {creativity}\n    seed = {}\n    tiles = [\n        {}\n    ]",
        text(&dit.to_string_lossy()),
        text(&vae.to_string_lossy()),
        seed & 0x7fff_ffff,
        list.join(",\n        ")
    );
    SCRIPT.replace("@VARS@", &vars)
}

/// `img` enlarged by `scale`, as `vosr::upscale`; `creativity` 0–8.
#[allow(clippy::too_many_arguments)] // the shared upscaler arguments plus creativity
pub(crate) fn upscale(
    img: Image<'_>,
    scale: usize,
    creativity: u32,
    seed: u64,
    skip: &dyn Fn(usize, usize, usize) -> bool,
    tick: &dyn Fn(f32) -> bool,
    sink: &mut dyn FnMut(usize, &[Px]),
) -> Result<(), Error> {
    let cli = sd_cli().ok_or(Error::NotReady)?;
    let (dit, vae) = (PACK.file(0).ok_or(Error::NotReady)?, PACK.file(1).ok_or(Error::NotReady)?);
    // A preview that was just called off, or a Generative Fill, may still be finishing.
    let _busy = loop {
        match genfill::claim() {
            Ok(b) => break b,
            Err(_) if tick(0.0) => std::thread::sleep(std::time::Duration::from_millis(100)),
            Err(_) => return Err(fail("cancelled")),
        }
    };
    let grid = Grid { side: SIDE, overlap: SIDE / 4, factor: scale };
    let tmp = TempDir::new("imagine-upscale")?;
    let go = |done: f32| if tick(done) { Ok(()) } else { Err(fail("cancelled")) };

    let mut wanted = Vec::new();
    let places = grid.places(img);
    for (i, at) in places.iter().enumerate() {
        go(0.05 * i as f32 / places.len().max(1) as f32)?;
        if !skip(at.x / scale, at.y / scale, grid.small()) {
            let t = grid.enlarged(img, *at);
            write_png(&tmp.0.join(name("in", i)), SIDE, SIDE, &|k| t.px.get(k).copied().unwrap_or([0.0; 3]).map(to8))?;
            wanted.push(i);
        }
    }
    if !wanted.is_empty() {
        let file = tmp.0.join("upscale.dgl");
        std::fs::write(&file, script(&dit, &vae, scale, creativity.min(MAX_CREATIVITY), seed, &wanted)).map_err(fail)?;
        let mut c = Command::new(&cli);
        // The script's file names are relative to the temporary folder.
        c.args(["-M", "dgl", "--script"]).arg(&file).arg("-v").current_dir(&tmp.0);
        let mut log = RunLog::start("AI Upscale (Creative)", "ai-upscale.log");
        log.line(&format!("{} x {} px, {scale}x, creativity {creativity}, {} tiles", img.w, img.h, wanted.len()));
        crate::native::release_gpu();
        log.line(&genfill::gpu_snapshot("graphics card before"));
        let stop = std::cell::Cell::new(false);
        let share = |f: f32| stop.set(stop.get() || !tick(0.05 + 0.9 * f));
        let res = genfill::run(c, Steps::Files { dir: &tmp.0, start: "out_", total: wanted.len() }, &|| stop.get(), &share, &mut log);
        log.line(&genfill::gpu_snapshot("graphics card after"));
        res.map_err(|e| log.fail(e))?;
    }
    let mut i = 0usize;
    grid.stitch(
        img,
        false,
        &mut |at| {
            go(0.95 + 0.05 * i as f32 / places.len().max(1) as f32)?;
            let up = grid.enlarged(img, at);
            let made = wanted.binary_search(&i).is_ok();
            let file = tmp.0.join(name("out", i));
            i += 1;
            if !made {
                return Ok(up);
            }
            let (w, h, px) = read_png(&file)?;
            if (w, h) != (SIDE, SIDE) {
                return Err(fail(format!("the model drew {w} x {h} pixels instead of {SIDE} x {SIDE}")));
            }
            let mut tile = Tile { side: SIDE, px };
            match_colours(&mut tile, &up);
            tile.px.iter_mut().for_each(|p| *p = p.map(|v| v.clamp(0.0, 1.0)));
            Ok(tile)
        },
        sink,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_script_gets_its_values_as_dgl_text() {
        let s = script(Path::new(r"C:\Users\x y\dit.safetensors"), Path::new("vae"), 4, 3, 7, &[0, 12]);
        assert!(s.contains(r#"dit_path = "C:\\Users\\x y\\dit.safetensors""#), "{s}");
        assert!(s.contains(r#"{input = "in_00012.png", output = "out_00012.png"}"#));
        assert!(s.contains("creativity = 3") && !s.contains("@VARS@"));
    }
}
