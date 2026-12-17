//! fork(search-names): Imagine's own colour tokens with a fixed meaning, the same in every theme (UPSTREAM.md ›
//! One label table, glossary and component map). Everything else comes from `theme::Tokens`.
//! Use these instead of colour literals, so a colour is changed once for the whole app.

use egui::Color32;

/// `c` at `alpha` (0..=255), for fills and halos of a token colour.
pub(crate) const fn with_alpha(c: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied_const(c.r(), c.g(), c.b(), alpha)
}

/// Animation states (Blender's meanings): keyed, animated, changed but not keyed, recording.
pub(crate) mod anim {
    use egui::Color32;

    /// A value with a keyframe on this frame.
    pub(crate) const KEY: Color32 = Color32::from_rgb(217, 178, 58);
    pub(crate) const KEY_INK: Color32 = Color32::from_rgb(29, 22, 6);
    /// An animated value between keyframes.
    pub(crate) const ANIM: Color32 = Color32::from_rgb(62, 127, 80);
    pub(crate) const ANIM_INK: Color32 = Color32::from_rgb(233, 247, 236);
    pub(crate) const ANIM_TEXT: Color32 = Color32::from_rgb(125, 211, 148);
    /// Changed but not keyed yet.
    pub(crate) const PEND: Color32 = Color32::from_rgb(208, 115, 47);
    pub(crate) const PEND_INK: Color32 = Color32::from_rgb(31, 15, 4);
    /// Auto Key (recording) on.
    pub(crate) const REC: Color32 = Color32::from_rgb(229, 72, 77);
    pub(crate) const REC_TEXT: Color32 = Color32::from_rgb(255, 179, 181);
    /// A layer's clip bar on the timeline, its edge and its start dot.
    pub(crate) const CLIP: Color32 = Color32::from_rgb(127, 224, 196);
    pub(crate) const CLIP_FILL: Color32 = super::with_alpha(Color32::from_rgb(80, 210, 170), 40);
    /// The line between a property's first and last keyframe.
    pub(crate) const KEY_SPAN: Color32 = super::with_alpha(Color32::from_rgb(189, 189, 198), 60);
    /// The dark outline round a keyframe.
    pub(crate) const KEY_OUTLINE: Color32 = Color32::from_rgb(13, 13, 15);
    /// fork(animation): the timeline's fixed tints, the same in every theme: a layer line's faint
    /// band, the line under each row, the veil over a locked layer's line, the shade outside
    /// Start..End, text on the accent (the playhead's frame number, a curve handle's ring), the
    /// film strip's sprocket holes when on, and the easing curve's grid and frame.
    pub(crate) fn row_tint() -> Color32 {
        Color32::from_white_alpha(4)
    }
    pub(crate) fn row_line() -> Color32 {
        Color32::from_white_alpha(8)
    }
    pub(crate) const LOCKED_VEIL: Color32 = Color32::from_black_alpha(40);
    pub(crate) const OUT_OF_RANGE: Color32 = Color32::from_black_alpha(97);
    pub(crate) const ON_ACCENT: Color32 = Color32::WHITE;
    pub(crate) const STRIP_HOLE: Color32 = Color32::from_black_alpha(160);
    pub(crate) fn ease_grid() -> Color32 {
        Color32::from_white_alpha(10)
    }
    pub(crate) fn ease_frame() -> Color32 {
        Color32::from_white_alpha(18)
    }
    /// A hovered preset's × in the easing panel.
    pub(crate) const DELETE_HOT: Color32 = Color32::WHITE;
}

/// fork(transform): the veil over everything outside an isolated group (Move tool isolation mode), as
/// Illustrator dims what is not isolated.
pub(crate) const ISOLATION_VEIL: Color32 = with_alpha(Color32::WHITE, 140);

/// fork(live-effects): on-image handles of effects (Lens Flare's flares, an effect's centre, light and path
/// points): a dark outline under a light line, so they read on any image.
pub(crate) mod handle {
    use egui::Color32;

    /// The dark outline under every handle line.
    pub(crate) const SHADOW: Color32 = Color32::from_black_alpha(150);
    /// The light line over it, and a held handle's fill.
    pub(crate) const LINE: Color32 = Color32::from_rgba_premultiplied(235, 235, 235, 235);
    /// The thin edge round a solid white handle.
    pub(crate) const EDGE: Color32 = Color32::from_black_alpha(180);
    /// Widths of the outline and the line over it.
    pub(crate) const SHADOW_WIDTH: f32 = 3.0;
    pub(crate) const LINE_WIDTH: f32 = 1.5;
}

/// The soft highlight behind the part of a layer name the Layers search matched (fork(layers-panel)).
pub(crate) const FIND_MATCH: Color32 = with_alpha(Color32::from_rgb(242, 184, 75), 80);

/// Layer kinds (PIX, VEC, TXT, ADJ, SMO, FIL), in the Layers rows, chips and Finder menu.
pub(crate) mod kind {
    use egui::Color32;

    pub(crate) const PIXEL: Color32 = Color32::from_rgb(0x6C, 0xB8, 0xF0);
    pub(crate) const VECTOR: Color32 = Color32::from_rgb(0xF7, 0x97, 0x4A);
    pub(crate) const TYPE: Color32 = Color32::from_rgb(0x45, 0xD4, 0x8A);
    pub(crate) const ADJUST: Color32 = Color32::from_rgb(0xF2, 0xC9, 0x4B);
    pub(crate) const SMART: Color32 = Color32::from_rgb(0xC0, 0x8C, 0xFF);
    pub(crate) const FILL: Color32 = Color32::from_rgb(0x3F, 0xD0, 0xC9);
    /// An effect row's Blending Options button (UPSTREAM.md › Effect rows line up).
    pub(crate) const EFFECT: Color32 = Color32::from_rgb(0xF2, 0x7A, 0xC0);
}

/// fork(layers-panel): Layer Stripes (UPSTREAM.md › Layer Stripes): the colours every other band in the Layers
/// panel moves toward, and how far one slider step moves it (alpha out of 255).
pub(crate) mod stripes {
    use egui::Color32;

    pub(crate) const LIGHTER: Color32 = Color32::WHITE;
    pub(crate) const DARKER: Color32 = Color32::BLACK;
    pub(crate) const STEP_ALPHA: f32 = 7.0;
}

/// fork(vector-tools): the red of a cut or erase in progress (Shape Builder ⌥-delete, Knife trail,
/// Vector Eraser trail at [`with_alpha`]).
pub(crate) const CUT: Color32 = Color32::from_rgb(230, 70, 70);

/// fork(vector-effects): the cyan of a vector effect's guides on the image (the Symmetry axis and
/// its handles, the Lattice Warp grid and points).
pub(crate) const EFFECT_GUIDE: Color32 = Color32::from_rgb(0, 190, 255);

/// fork(vector-panels): Fill and Stroke chips (docs/fork/vector-panels.md): the paper behind None's
/// slash and the "?" of differing selected shapes, and the "?"'s ink. Illustrator's look, the same
/// in every theme.
pub(crate) mod chip {
    use egui::Color32;

    pub(crate) const PAPER: Color32 = Color32::WHITE;
    pub(crate) const MIXED_INK: Color32 = Color32::from_gray(40);
}

/// fork(colour): swatch tiles (Swatches panel, colour picker row, folder strips): the faint inner
/// edge that keeps a dark colour's shape on the dark panel.
pub(crate) mod swatch {
    use egui::Color32;

    pub(crate) fn edge() -> Color32 {
        Color32::from_white_alpha(20)
    }
}
