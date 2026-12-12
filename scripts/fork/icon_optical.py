# fork: optical size correction for toolbar icons (UPSTREAM.md > Even toolbar icons).
# Renders every toolbar icon the way the app does (same SVG, white, stroke 1.75, resvg), measures
# its ink and writes a per-icon scale and centre offset to crates/ui-egui/src/icon_optical.rs, so
# every glyph reads the same size in its box with the same stroke.
#   pip install resvg-py numpy pillow
#   python3 scripts/fork/icon_optical.py            regenerate icon_optical.rs
#   python3 scripts/fork/icon_optical.py --check    fail if an icon is missing or out of tolerance
#   python3 scripts/fork/icon_optical.py --sheet DIR   before/after contact sheets as PNG
import io, math, os, re, sys
import numpy as np
import resvg_py
from PIL import Image, ImageDraw, ImageFont

REPO = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
SRC = os.path.join(REPO, 'crates/ui-egui/src')
TARGET = 19.0           # optical size on the 24-unit grid (a circle this wide)
MAX_EXTENT = 21.0       # nothing grows wider or taller than this
SCALE = (0.8, 1.2)      # never resize an icon more than this
STROKE = 1.75           # the app's stroke (icons.rs SvgStyle)
TOL_EXTENT = (17.5, 21.5)  # --check: ink box after correction, in grid units
TOL_CENTRE = 0.5

def toolbar_icons():
    s = open(os.path.join(SRC, 'icons.rs')).read()
    body = re.search(r'pub fn tool_icon\(t: Tool\).*?\n}\n', s, re.S).group(0)
    return sorted(set(re.findall(r'=> "([^"]+)"', body)) | {'square-dashed', 'app-window', 'ellipsis'})

def table(path):
    return dict(re.findall(r'\("([^"]+)",\s*include_bytes!\("([^"]+)"\)\)', open(path).read()))

BASE = table(os.path.join(SRC, 'icon_data.rs'))
TABLER = table(os.path.join(SRC, 'icon_tabler.rs'))
HUGE = table(os.path.join(SRC, 'icon_huge.rs'))

def raw(name):
    rel = HUGE.get(name) or TABLER.get(name) or BASE.get(name)
    if rel is None:
        return None
    return open(os.path.normpath(os.path.join(SRC, rel))).read()

def shipped(svg):
    return svg.replace('currentColor', '#ffffff').replace('stroke-width="2"', f'stroke-width="{STROKE}"')

def corrected(svg, sc, cx, cy):
    """Mirror of icon_optical.rs::apply."""
    side = 24.0 / sc
    svg = svg.replace('viewBox="0 0 24 24"', f'viewBox="{cx + 12 - side / 2:.3f} {cy + 12 - side / 2:.3f} {side:.3f} {side:.3f}"', 1)
    def sw(m):
        v = float(m.group(1))
        v = STROKE if v in (2.0, 1.5) else v
        return f'stroke-width="{v / sc:.3f}"'
    return re.sub(r'stroke-width="([0-9.]+)"', sw, svg).replace('currentColor', '#ffffff')

def alpha(svg, px):
    png = resvg_py.svg_to_bytes(svg_string=svg, width=px, height=px)
    return np.array(Image.open(io.BytesIO(bytes(png))).convert('RGBA'))[:, :, 3].astype(float) / 255

def hull_area(xs, ys):
    pts = sorted(set(zip(xs.tolist(), ys.tolist())))
    if len(pts) < 3:
        return 0.0
    cross = lambda o, a, b: (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
    lo, hi = [], []
    for p in pts:
        while len(lo) >= 2 and cross(lo[-2], lo[-1], p) <= 0: lo.pop()
        lo.append(p)
    for p in reversed(pts):
        while len(hi) >= 2 and cross(hi[-2], hi[-1], p) <= 0: hi.pop()
        hi.append(p)
    h = lo[:-1] + hi[:-1]
    return abs(sum(h[i][0] * h[i - 1][1] - h[i - 1][0] * h[i][1] for i in range(len(h)))) / 2

def measure(svg, px=240):
    a = alpha(svg, px)
    k = 24 / px
    ys, xs = np.nonzero(a > 0.1)
    x0, x1, y0, y1 = xs.min(), xs.max() + 1, ys.min(), ys.max() + 1
    w, h = (x1 - x0) * k, (y1 - y0) * k
    hull = hull_area(xs, ys) * k * k
    # Optical size: half the longest side, half the convex area as a circle's diameter. A square
    # comes out ~6% bigger than a circle of the same width, a thin line much smaller.
    eff = 0.5 * max(w, h) + 0.5 * math.sqrt(hull) / 0.886
    return dict(w=w, h=h, cx=(x0 + x1) / 2 * k - 12, cy=(y0 + y1) / 2 * k - 12, eff=eff)

def fit(name):
    svg = raw(name)
    m = measure(shipped(svg))
    if name == 'ellipsis':  # three dots: not a glyph to size up, only centred
        return 1.0, round(m['cx'], 2), round(m['cy'], 2)
    sc = min(SCALE[1], max(SCALE[0], TARGET / m['eff']))
    sc = min(sc, MAX_EXTENT / max(m['w'], m['h']))
    return round(sc, 3), round(m['cx'], 2), round(m['cy'], 2)

def generate():
    rows = [(n, *fit(n)) for n in toolbar_icons()]
    with open(os.path.join(SRC, 'icon_optical.rs'), 'w') as f:
        f.write(OPTICAL_RS_HEAD)
        f.write('pub(crate) static OPTICAL: &[(&str, f32, f32, f32)] = &[\n')
        for n, sc, cx, cy in rows:
            f.write(f'    ("{n}", {sc:.3f}, {cx:.2f}, {cy:.2f}),\n')
        f.write('];\n')
        f.write(OPTICAL_RS_TAIL)
    print(len(rows), 'toolbar icons written to icon_optical.rs')

def current_table():
    s = open(os.path.join(SRC, 'icon_optical.rs')).read()
    return {n: (float(a), float(b), float(c)) for n, a, b, c in re.findall(r'\("([^"]+)", ([-0-9.]+), ([-0-9.]+), ([-0-9.]+)\)', s)}

def check():
    tab, bad = current_table(), []
    for n in toolbar_icons():
        svg = raw(n)
        if svg is None: bad.append(f'{n}: no SVG'); continue
        if n not in tab: bad.append(f'{n}: not in icon_optical.rs (rerun the script)'); continue
        c = corrected(svg, *tab[n])
        widths = {float(v) * tab[n][0] for v in re.findall(r'stroke-width="([0-9.]+)"', c)}
        if not any(abs(w - STROKE) < 0.01 for w in widths): bad.append(f'{n}: stroke {sorted(widths)} is not {STROKE}')
        m = measure(c)
        ext = max(m['w'], m['h'])
        if n != 'ellipsis' and not TOL_EXTENT[0] <= ext <= TOL_EXTENT[1]: bad.append(f'{n}: size {ext:.1f} outside {TOL_EXTENT}')
        if abs(m['cx']) > TOL_CENTRE or abs(m['cy']) > TOL_CENTRE: bad.append(f'{n}: off centre ({m["cx"]:+.2f}, {m["cy"]:+.2f})')
    print('\n'.join(bad) if bad else f'{len(toolbar_icons())} toolbar icons OK')
    return not bad

def sheets(out):
    os.makedirs(out, exist_ok=True)
    tab = current_table()
    names = toolbar_icons()
    bg, fg = (37, 37, 41), (205, 205, 214)
    try:
        font = ImageFont.truetype('/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf', 13)
        big = ImageFont.truetype('/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf', 22)
    except OSError:
        font = big = ImageFont.load_default()
    def tile(svg, px):
        im = Image.new('RGBA', (px, px), fg + (0,))
        im.putalpha(Image.fromarray((alpha(svg, px) * 255).astype('uint8')))
        return im
    def svg_for(n, after):
        return corrected(raw(n), *tab[n]) if after and n in tab else shipped(raw(n))
    cols, cw, ch = 11, 130, 150
    rows = (len(names) + cols - 1) // cols
    for after in (False, True):
        im = Image.new('RGB', (cols * cw + 20, rows * ch + 60), bg)
        d = ImageDraw.Draw(im)
        d.text((14, 14), 'After: even size and centre' if after else 'Before', fill=(255, 255, 255), font=big)
        for i, n in enumerate(names):
            x, y = 10 + (i % cols) * cw, 50 + (i // cols) * ch
            s = 96; ox, oy = x + (cw - s) // 2, y + 4
            d.rectangle([ox, oy, ox + s - 1, oy + s - 1], fill=(30, 30, 33))
            g, c, cy = s * TARGET / 24, ox + s / 2, oy + s / 2
            d.ellipse([c - g / 2, cy - g / 2, c + g / 2, cy + g / 2], outline=(90, 70, 160))
            t = tile(svg_for(n, after), s); im.paste(t, (ox, oy), t)
            d.text((x + 6, y + 104), n[:18], fill=(170, 170, 180), font=font)
        im.save(os.path.join(out, 'icons-after.png' if after else 'icons-before.png'))
    print('sheets written to', out)

OPTICAL_RS_HEAD = '''//! fork(toolbar): optical size correction for toolbar icons (UPSTREAM.md › Even toolbar icons).
//! Icons from different sets fill their 24-unit box differently (Tabler leaves 2 units of margin,
//! our own and Lucide's reach the edge; a square looks bigger than a circle of the same width).
//! Each toolbar icon gets a scale and the centre of its ink, measured by
//! `scripts/fork/icon_optical.py`, which also generates the table below. Applied by changing the
//! SVG's viewBox, with stroke widths divided by the scale so every glyph keeps the same 1.75 stroke.
//! Only the toolbar, its flyouts and the options bar's tool icon use the corrected set; cursors
//! keep the plain glyphs, whose hotspots are measured on them.

// Generated by scripts/fork/icon_optical.py: (icon, scale, ink centre x, ink centre y) in grid units.
'''

OPTICAL_RS_TAIL = '''
/// The corrected SVG for `name`, or `None` when it needs none or isn't a plain 24-unit icon.
pub(crate) fn apply(name: &str, svg: &[u8]) -> Option<Vec<u8>> {
    let &(_, scale, cx, cy) = OPTICAL.iter().find(|(n, ..)| *n == name)?;
    if !(scale.is_finite() && scale > 0.0) || (scale == 1.0 && cx == 0.0 && cy == 0.0) {
        return None;
    }
    let text = std::str::from_utf8(svg).ok()?;
    let side = 24.0 / scale;
    let view = format!("viewBox=\\"{:.3} {:.3} {side:.3} {side:.3}\\"", cx + 12.0 - side / 2.0, cy + 12.0 - side / 2.0);
    let text = text.replacen("viewBox=\\"0 0 24 24\\"", &view, 1);
    if !text.contains(&view) {
        return None;
    }
    // Every stroke width divided by the scale; the set's default 2 (and 1.5 in one older glyph)
    // becomes the app's 1.75 first. Three decimals, so the icon set's own `"2"` swap never matches.
    const KEY: &str = "stroke-width=\\"";
    let mut out = String::with_capacity(text.len() + 64);
    let mut rest = text.as_str();
    while let Some(at) = rest.find(KEY) {
        let (head, tail) = rest.split_at(at + KEY.len());
        out.push_str(head);
        let Some(end) = tail.find('"') else {
            rest = tail;
            break;
        };
        let (value, after) = tail.split_at(end);
        match value.trim().parse::<f32>() {
            Ok(v) if v.is_finite() => {
                let v = if v == 2.0 || v == 1.5 { 1.75 } else { v };
                out.push_str(&format!("{:.3}", v / scale));
            }
            _ => out.push_str(value),
        }
        rest = after;
    }
    out.push_str(rest);
    Some(out.into_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::Tool;

    /// Ink box of a corrected toolbar icon at 96 px, in 24-unit grid coordinates.
    fn ink_box(name: &str) -> (f32, f32, f32, f32) {
        let egui::ImageSource::Bytes { bytes, .. } = crate::icons::toolbar_source(name) else { panic!("{name}: not embedded") };
        let px = 96_u32;
        let img = egui_extras::image::load_svg_bytes_with_size(
            bytes.as_ref(),
            egui::load::SizeHint::Size { width: px, height: px, maintain_aspect_ratio: true },
            &Default::default(),
        )
        .unwrap();
        let (mut x0, mut y0, mut x1, mut y1) = (px as usize, px as usize, 0, 0);
        for (i, p) in img.pixels.iter().enumerate() {
            if p.a() > 25 {
                let (x, y) = (i % px as usize, i / px as usize);
                (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
            }
        }
        assert!(x1 > x0 && y1 > y0, "{name}: no ink");
        let k = 24.0 / px as f32;
        (x0 as f32 * k, y0 as f32 * k, x1 as f32 * k, y1 as f32 * k)
    }

    #[test]
    fn every_toolbar_icon_is_corrected_and_resolves() {
        for t in Tool::ALL {
            let name = crate::icons::tool_icon(t);
            assert!(OPTICAL.iter().any(|(n, ..)| *n == name), "{name} ({t:?}) has no entry: run scripts/fork/icon_optical.py");
            assert!(crate::icons::exists(name), "{name} ({t:?}) has no SVG");
        }
    }

    #[test]
    fn toolbar_icons_share_size_centre_and_stroke() {
        let mut names: Vec<&str> = Tool::ALL.iter().map(|t| crate::icons::tool_icon(*t)).collect();
        names.extend(["square-dashed", "app-window"]);
        for name in names {
            let (x0, y0, x1, y1) = ink_box(name);
            let extent = (x1 - x0).max(y1 - y0);
            assert!((17.0..=22.0).contains(&extent), "{name}: ink is {extent:.1} of 24 units, outside the shared size");
            let (cx, cy) = ((x0 + x1) / 2.0 - 12.0, (y0 + y1) / 2.0 - 12.0);
            assert!(cx.abs() <= 0.75 && cy.abs() <= 0.75, "{name}: off centre by ({cx:+.2}, {cy:+.2})");
            let egui::ImageSource::Bytes { bytes, .. } = crate::icons::toolbar_source(name) else { panic!() };
            let svg = String::from_utf8_lossy(bytes.as_ref());
            assert!(!svg.contains("stroke-width=\\"2\\"") && !svg.contains("stroke-width=\\"1.5\\""), "{name}: stroke not normalised");
        }
    }

    #[test]
    fn bad_svg_is_left_alone() {
        assert!(apply("crop", b"<svg viewBox=\\"0 0 16 16\\"/>").is_none());
        assert!(apply("crop", &[0xff, 0xfe]).is_none());
        assert!(apply("not-a-toolbar-icon", b"<svg viewBox=\\"0 0 24 24\\"/>").is_none());
        let out = apply("crop", b"<svg viewBox=\\"0 0 24 24\\" stroke-width=\\"2\\"><path stroke-width=\\"x\\" stroke-width=\\"").unwrap();
        assert!(String::from_utf8(out).unwrap().contains("stroke-width=\\"x\\""));
    }
}
'''

if __name__ == '__main__':
    if '--check' in sys.argv:
        sys.exit(0 if check() else 1)
    elif '--sheet' in sys.argv:
        sheets(sys.argv[sys.argv.index('--sheet') + 1])
    else:
        generate()
        check()
