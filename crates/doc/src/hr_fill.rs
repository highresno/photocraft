//! fork(live-effects): Fill Opacity hides a layer's own pixels, not its Effects (UPSTREAM.md › Fill hides the
//! layer, not its Effects).
//!
//! As in Photoshop, a layer effect (shadow, glow, stroke, bevel, satin, overlays, inner effects)
//! stays at full strength when Fill goes down; only the layer's own pixels fade. Effects that add
//! light on top of the picture (Smart Glow, Rim Light, Volumetric Light, Lens Flare) do the same:
//! at Fill 0 % only their light shows. Effects in a live stack are rendered by the engine, so when
//! a stack holds such an effect the engine applies Fill inside the stack (it renders what the layer
//! shows at its Fill) and the compositor draws the result at Fill 100 % ([`Layer::drawn_fill`]).
//! Layer Opacity still fades everything.

use crate::{Layer, LayerContent, STYLE_STAGE, SmartFilter, is_vector_filter};

/// Live filters that add light on top of the picture: at low Fill their light stays.
/// fork(pixel-effects): both Lens Flares, ours (`hrLensFlare`) and the classic one; Light Leak, Bokeh, Dust.
pub const FILL_FREE_LIGHTS: [&str; 9] = [
    "filter.stylize.hrSmartGlow",
    "filter.render.hrRimLight",
    "filter.render.hrVolumetricLight",
    "filter.render.hrLensFlare",
    "filter.render.lensFlare",
    // fork(pixel-effects): UPSTREAM.md › Light Leak, Bokeh and Dust
    "filter.render.hrLightLeak",
    "filter.render.hrBokeh",
    "filter.render.hrDust",
    // fork(pixel-effects): the sides, not a light, but they stay too (UPSTREAM.md › Extrude)
    crate::EXTRUDE_STAGE,
];

/// Whether stage `f` stays at full strength when Fill goes down: a layer effect drawn in pixels, or
/// a light ([`FILL_FREE_LIGHTS`]).
pub fn keeps_fill(f: &SmartFilter) -> bool {
    (f.command == STYLE_STAGE && !is_vector_filter(f)) || FILL_FREE_LIGHTS.contains(&f.command.as_str())
}

impl Layer {
    /// Whether the layer's Fill is applied inside its Effects stack: the stack renders and shows
    /// an effect that [`keeps_fill`].
    pub fn fill_in_stack(&self) -> bool {
        let stack = match &self.content {
            LayerContent::Smart(sm) => Some(sm),
            _ if self.live_active() => self.effects.live.as_deref(),
            _ => None,
        };
        stack.is_some_and(|sm| sm.filters_enabled && sm.smart_filters.iter().any(|f| f.visible && keeps_fill(f)))
    }

    /// The Fill the compositor draws the layer at: 100 % when its stack already applied it
    /// ([`Layer::fill_in_stack`]), else its Fill.
    pub fn drawn_fill(&self) -> f32 {
        if self.fill_in_stack() { 1.0 } else { self.fill_opacity }
    }
}
