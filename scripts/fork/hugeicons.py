# fork: regenerates crates/ui-egui/src/icon_huge.rs and assets/icons/hugeicons/ (UPSTREAM.md > Hugeicons).
# Hugeicons Free (stroke rounded, MIT) ships its icons as JS arrays, not SVG files. Usage:
#   npm pack @hugeicons/core-free-icons && tar xzf hugeicons-core-free-icons-*.tgz
#   HUGEICONS=package python3 scripts/fork/hugeicons.py
# Every SVG is written with the app's 1.75 stroke, so Hugeicons and the Tabler fallbacks match.
import os, re, shutil, sys
PKG = os.environ.get('HUGEICONS', 'node_modules/@hugeicons/core-free-icons')
REPO = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
STROKE = '1.75'
# Lucide (or PhotoCraft) icon name -> Hugeicons name. None: no good match, the Tabler (or original)
# icon stays. Names not listed use the Hugeicons icon of the same name, or name-01, if one exists.
# A trailing '*' fills the shape. Reviewed with Magnus in the icon atlas, 2026-12-05.
RENAME = {
    'adjustment-layer': 'layer-mask-02', 'layer-mask': 'layer-mask-01',
    'align-center': 'text-align-center', 'align-justify': 'text-align-justify-left',
    'align-left': 'text-align-left', 'align-right': 'text-align-right',
    'align-edge-bottom': 'align-bottom', 'align-edge-top': 'align-top', 'align-edge-left': 'align-left',
    'align-edge-right': 'align-right', 'align-edge-hcenter': 'align-horizontal-center', 'align-edge-vcenter': 'align-vertical-center',
    'distribute-left': 'distribute-horizontal-left', 'distribute-hcenter': 'distribute-horizontal-center',
    'distribute-right': 'distribute-horizontal-right', 'distribute-top': 'distribute-vertical-top',
    'distribute-vcenter': 'distribute-vertical-center', 'distribute-bottom': 'distribute-vertical-bottom',
    'distribute-horizontal': 'align-horizontal-space-between', 'distribute-vertical': 'align-vertical-space-between',
    'vertical-align-top': 'align-box-top-center', 'vertical-align-middle': 'align-box-middle-center',
    'vertical-align-bottom': 'align-box-bottom-center',
    'arrow-down-up': 'arrow-data-transfer-vertical',
    'bandage-sparkle': None, 'brush-replace': 'ai-paintbrush', 'clip-below': None, 'clip-release': None,
    'convert-point': 'anchor-point', 'pen-tool': 'pen-tool-03', 'pen-add-anchor': 'pen-tool-add',
    'pen-delete-anchor': 'pen-tool-minus', 'pen-curvature': 'ease-curve-control-points', 'pen-freeform': None,
    'crop-overlay-grid': 'grid', 'crop-overlay-thirds': 'grid-table', 'crop-overlay-diagonal': None,
    'crop-overlay-golden-ratio': None, 'crop-overlay-golden-spiral': None, 'crop-overlay-triangle': None,
    'direct-select': 'cursor-02', 'mouse-pointer-2': 'cursor-01',
    'ellipse-dashed': 'circle-dashed', 'eraser-background': 'ai-background-eraser', 'eraser-magic': 'ai-eraser',
    'font-similar': None, 'font-variable': 'variable', 'frame-placeholder': 'cancel-square', 'gradient': None,
    'grid-2x2': 'grid-2x-2', 'grid-3x3': 'grid-table', 'history-brush': None, 'lasso-magnetic': 'lasso-tool-02',
    'link-2': 'link-01', 'maximize-2': 'arrow-expand', 'marquee-column': None, 'marquee-row': None,
    'painting-symmetry': None, 'symmetry-diagonal': None, 'symmetry-dual': None,
    'symmetry-horizontal': 'flip-horizontal', 'symmetry-vertical': 'flip-vertical',
    'path-op-combine': 'pathfinder-unite', 'path-op-exclude': 'pathfinder-exclude',
    'path-op-intersect': 'pathfinder-intersect', 'path-op-merge': 'pathfinder-merge',
    'path-op-subtract': 'pathfinder-minus-front', 'path-op-new-layer': 'layer-add',
    'path-op-divide': 'pathfinder-divide', 'path-op-trim': 'pathfinder-trim', 'path-op-crop': 'pathfinder-crop',
    'path-op-outline': 'pathfinder-outline', 'path-op-minus-back': 'pathfinder-minus-back',  # fork(vector-panels): Merge Shapes panel
    'perspective-crop': 'perspective', 'quick-selection': 'cursor-magic-selection-02',
    'redo-2': 'redo-01', 'undo-2': 'undo-03', 'rotate-cw': 'redo', 'rotate-ccw': 'undo',
    'sampler': 'crosshair', 'slice-knife': 'slice', 'slice-select': None, 'spirit-level': None,
    'star-filled': 'star*', 'text-cursor': 'input-cursor-text', 'text-warp': None, 'threshold': None,
    'type-mask': 'type-outline', 'type-mask-vertical': None, 'vector-shape': 'shapes-01',
    'swatch-picker': 'swatch',  # fork(colour) tool: Swatch Picker
    'style-picker': 'paint-roller',  # fork(colour) tool: Style Picker
    'knife': None,  # fork tool: Knife keeps its own drawn icon
    'dc-width': None,  # fork tool: Width keeps Vector's icon
    'shape-builder': 'union-circle',  # fork tool: Shape Builder
    'moon': 'moon-02', 'house': 'home-01', 'lock': 'square-lock-02', 'lock-open': 'square-unlock-02',
}

def kebab(js_name):
    n = js_name[:-len('Icon')]
    return re.sub(r'(?<=[a-z])(?=[A-Z0-9])|(?<=[0-9])(?=[A-Z])|(?<=[A-Z])(?=[A-Z][a-z])', '-', n).lower()

def library():
    esm = os.path.join(PKG, 'dist', 'esm')
    lib = {}
    for f in os.listdir(esm):
        if f.endswith('Icon.js'):
            lib[kebab(f[:-3])] = os.path.join(esm, f)
    return lib

def svg(js_path, filled):
    text = open(js_path, encoding='utf-8').read()
    body = ''
    for tag, attrs in re.findall(r'\["(\w+)", \{(.*?)\}\]', text):
        pairs = [(k, v) for k, v in re.findall(r'(\w+): "([^"]*)"', attrs) if k != 'key']
        out = []
        for k, v in pairs:
            k = re.sub(r'[A-Z]', lambda m: '-' + m.group(0).lower(), k)
            if k == 'stroke-width':
                v = STROKE
            out.append(f'{k}="{v}"')
        body += f'<{tag} {" ".join(out)}/>'
    if not body:
        sys.exit(f'no shapes in {js_path}')
    fill = 'currentColor' if filled else 'none'
    return f'<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="{fill}">{body}</svg>\n'

lib = library()
names = sorted(f[:-4] for f in os.listdir(f'{REPO}/assets/icons') if f.endswith('.svg'))
out = os.path.join(REPO, 'assets/icons/hugeicons')
if os.path.isdir(out): shutil.rmtree(out)
os.makedirs(out)
rows, kept = [], []
for n in names:
    h = RENAME.get(n, n if n in lib else (n + '-01' if n + '-01' in lib else None))
    if h is None:
        kept.append(n); continue
    filled = h.endswith('*'); h = h.rstrip('*')
    if h not in lib: sys.exit(f'missing hugeicon {h} for {n}')
    fn = h + ('-filled' if filled else '') + '.svg'
    with open(os.path.join(out, fn), 'w') as f: f.write(svg(lib[h], filled))
    rows.append((n, fn))
shutil.copy(os.path.join(PKG, 'LICENSE.md'), os.path.join(out, 'LICENSE-hugeicons.txt'))
with open(f'{REPO}/crates/ui-egui/src/icon_huge.rs', 'w') as f:
    f.write('//! fork(toolbar): Hugeicons Free (stroke rounded, MIT, <https://hugeicons.com>) drawn in place of the\n')
    f.write('//! Tabler and Lucide icons (UPSTREAM.md › Hugeicons). Call sites keep upstream\'s Lucide names;\n')
    f.write('//! this table maps each name to its Hugeicons glyph. A name not listed falls back to Tabler, then\n')
    f.write('//! to the original SVG. Generated by `scripts/fork/hugeicons.py`.\n\n')
    f.write('pub static HUGE: &[(&str, &[u8])] = &[\n')
    for n, fn in rows:
        f.write(f'    ("{n}", include_bytes!("../../../assets/icons/hugeicons/{fn}")),\n')
    f.write('];\n')
print(len(rows), 'mapped;', len(kept), 'kept:', ' '.join(kept))
