//! fork(search-names): the ONE table of Magnus's display names (UPSTREAM.md › One label table; `GLOSSARY.md` at
//! the repository root lists every concept with its UI name and code name).
//!
//! Code, command ids, menu paths used for logic, files and settings keep upstream's (generic)
//! English. What Magnus sees is looked up here, so renaming something in the UI is one row here
//! plus one row in `GLOSSARY.md`, never a hunt through the code. Only English is renamed; other
//! languages show their own translation.
//!
//! - [`FEATURES`]: one row per feature, by its command id (the code name, never renamed; tools by
//!   their `tools.select.*` id): the name Magnus sees when it differs from the code's label, and the other names search finds it
//!   by (other apps' names). [`english_id`] and [`aliases`] read it; a renamed feature's code label
//!   is also renamed wherever it shows as text (menus, Search, Layers rows, dialog titles).
//! - [`english`]: whole strings and renamed words (every `tr`/`tr_ctx`/`tr_id` lookup checks
//!   this first).
//! - [`top_menu`]: names of top-level menus.
//! - [`menu_segment`]: where an engine command's menu path lands when upstream's submenus were
//!   merged.
//!
//! So code and menu catalogue rows keep upstream's text ("Copy Layer Style"); never write a
//! renamed label into them.
//!
//! The app's name ("Imagine" for "PhotoCraft") is applied separately by `hr_app_name`, since it
//! rewrites inside any text, translated or not.

/// One feature: its command id (code name), the name shown when it differs from the command's
/// own label, and other names Search finds it by.
pub(crate) struct Feature {
    pub id: &'static str,
    pub name: Option<&'static str>,
    pub aliases: &'static [&'static str],
}

const fn named(id: &'static str, name: &'static str, aliases: &'static [&'static str]) -> Feature {
    Feature { id, name: Some(name), aliases }
}

const fn aka(id: &'static str, aliases: &'static [&'static str]) -> Feature {
    Feature { id, name: None, aliases }
}

/// fork(pixel-effects): other names of each Blur type (by `hr_blur::TYPES` key), the first its full name
/// (Search's row "Zoom Blur  Effects › Blur").
pub(crate) const BLUR_TYPES: &[(&str, &[&str])] = &[
    ("gaussian", &["Gaussian Blur", "Gaussian"]),
    ("box", &["Box Blur"]),
    ("surface", &["Surface Blur"]),
    ("smart", &["Smart Blur"]),
    ("average", &["Average Blur", "Average"]),
    ("motion", &["Motion Blur", "Motion", "Directional Blur"]),
    ("path", &["Path Blur"]),
    ("spin", &["Spin Blur", "Radial Blur", "Rotational Blur"]),
    ("zoom", &["Zoom Blur", "Radial Blur", "Radial Zoom"]),
    ("lens", &["Lens Blur", "Bokeh", "Depth of Field", "Defocus", "Camera Lens Blur"]),
    ("field", &["Field Blur"]),
    ("iris", &["Iris Blur"]),
    ("tiltShift", &["Tilt-Shift", "Tilt Shift", "Tilt-Shift Blur"]),
    ("progressive", &["Progressive Blur", "Gradient Blur", "Variable Blur"]),
];

/// The full name of Blur type `key` ("Zoom Blur"), its Search row's name.
pub(crate) fn blur_type_name(key: &str) -> Option<&'static str> {
    BLUR_TYPES.iter().find(|(k, _)| *k == key).and_then(|(_, a)| a.first()).copied()
}

/// The other names Search finds Blur type `key` by.
pub(crate) fn blur_type_aliases(key: &str) -> Vec<&'static str> {
    BLUR_TYPES.iter().find(|(k, _)| *k == key).map(|(_, a)| a.to_vec()).unwrap_or_default()
}

/// Every feature with a name of Magnus's or search aliases. Rename: change `name` (the old name of
/// ours goes; other apps' names stay in `aliases`). Search ranks an exact alias like an exact name.
pub(crate) const FEATURES: &[Feature] = &[
    // fork(search-names): the common features under the words he and other apps use; the first hit for a
    // short word is the usual one (UPSTREAM.md › Fixes from the full app test)
    named("view.flipHorizontal", "Flip View Horizontal", &["Mirror View", "Mirror Canvas View"]),
    aka("edit.transform.flipHorizontal", &["Mirror", "Mirror Horizontal", "Flip Layer Horizontal"]),
    aka("edit.transform.flipVertical", &["Mirror Vertical", "Flip Layer Vertical"]),
    aka("edit.freeTransform", &["Transform", "Rotate", "Scale"]),
    named("image.duplicate", "Duplicate Image…", &["Duplicate Document"]),
    aka("layer.duplicate", &["Duplicate", "Copy Layer"]),
    aka("layer.flattenImage", &["Flatten", "Flatten Layers"]),
    aka("image.imageSize", &["Resize", "Resize Image", "Scale Image", "Resolution", "Resample"]),
    aka("layer.layerMask.revealAll", &["Mask", "Layer Mask", "Add Mask", "Add Layer Mask", "New Mask", "Pixel Mask"]),
    aka("layer.layerMask.hideAll", &["Black Mask", "Add Black Mask"]),
    aka("view.actualPixels", &["Zoom 100", "Zoom 100%", "Zoom to 100%", "Actual Pixels", "Actual Size", "1:1"]),
    aka("window.panel.layers", &["Opacity", "Layer Opacity", "Fill Opacity", "Blend Mode", "Blending Mode", "Transparency"]),
    aka("window.panel.character", &["Kerning", "Tracking", "Leading", "Font Size", "Text Size", "Letter Spacing", "Line Height", "Baseline Shift", "All Caps"]),
    aka("window.panel.properties", &["Text Outline", "Text Stroke", "Layer Properties"]),
    aka("tools.hrColorPicker", &["Colour Picker", "Pick Color", "Choose Color", "Foreground Color"]),
    aka("tools.swapColors", &["Swap Colors", "Swap Foreground and Background", "Exchange Colors"]),
    aka("tools.defaultColors", &["Default Colors", "Reset Colors", "Black and White Colors"]),
    aka("tools.increaseBrushSize", &["Brush Size", "Bigger Brush", "Larger Brush"]),
    aka("tools.decreaseBrushSize", &["Smaller Brush"]),
    aka("tools.increaseBrushHardness", &["Brush Hardness", "Hardness", "Harder Brush"]),
    aka("tools.decreaseBrushHardness", &["Softer Brush"]),
    aka("type.increaseSize", &["Bigger Text", "Increase Font Size", "Text Size Up"]),
    aka("type.decreaseSize", &["Smaller Text", "Decrease Font Size", "Text Size Down"]),
    aka("type.convertToShape", &["Create Outlines", "Outline Text", "Convert to Shape", "Convert to Outlines", "Convert to Curves", "Expand Text"]),
    aka("history.newSnapshot", &["Snapshot", "History Snapshot"]),
    aka("channel.new", &["New Alpha Channel", "Alpha Channel"]),
    aka("layerComp.new", &["New Comp"]),
    aka("layer.showOnly", &["Solo", "Isolate Layer", "Hide Others"]),
    // fork(layers-panel): UPSTREAM.md › Merged Copy in the Layers menu
    named("layer.stampVisible", "Merged Copy", &["Stamp Visible", "Merge Visible to New Layer", "New Layer from Visible"]),
    aka("layer.mergedCopySmart", &["Merged Copy as Smart Object", "Stamp Visible as Smart Object", "Merge to Smart Object", "Copy All Layers to Smart Object"]),
    // Effects (UPSTREAM.md › Live Effects)
    named("layer.smartFilter.blendingOptions", "Effect Blending Options…", &["Smart Filter Blending Options"]),
    aka("layer.layerStyle.blendingOptions", &["Layer Style", "Layer Effects", "fx"]),
    // Looks: a named group of effects, saved to the Looks library (UPSTREAM.md › Looks)
    aka("layer.liveEffects.look", &["Look", "Preset", "Effect Preset", "Effect Group", "Recipe", "Filter Preset", "Style Preset", "Effect Stack", "Group Effects"]),
    aka("window.hrLooksLibrary", &["Presets", "Preset Library", "Effect Presets", "Looks", "Graphic Styles", "Styles Panel", "Asset Library", "Recipes"]),
    // One mask system: `\` shows or hides the overlay of every selected mask (UPSTREAM.md › One mask system)
    named("layer.toggleMaskOverlay", "Show or Hide Mask Overlay", &["Rubylith", "Mask Overlay", "Quick Mask Overlay"]),
    // Convert to Layers: always a group, Effects on a clipped Adjustment Layer (UPSTREAM.md › Convert to Layers keeps the Effects)
    aka("layer.smartObjects.convertToLayers", &["Unpack Smart Object", "Ungroup Smart Object", "Un-smart", "Explode Smart Object"]),
    aka("filter.cameraRaw", &["Camera Raw Filter", "Camera Raw", "Develop"]),
    aka("edit.preferences.rawDefaults", &["Camera Raw Defaults"]),
    aka("select.selectAndMask", &["Refine Edge", "Refine Mask"]),
    aka("layer.setShy", &["Shy", "Hide Shy Layers", "Collapse Layer"]),
    aka("layer.lockLayers", &["Lock", "Lock Selection", "Lock Layer", "Lock All", "Disable Selection"]),
    aka("layer.unlockAll", &["Unlock All", "Unlock", "Unlock Layers", "Enable Selection"]),
    aka("layer.lockOthers", &["Lock Others", "Lock Other Layers", "Lock All Others"]),
    // Vector panels (docs/fork/vector-panels.md)
    aka("window.panel.mergeShapes", &["Shape Modes", "Boolean", "Boolean Operations", "Combine Shapes", "Union"]),
    aka("window.panel.align", &["Align Objects", "Distribute", "Distribute Spacing", "Key Object"]),
    aka("window.panel.stroke", &["Stroke Weight", "Line Weight", "Dashed Line", "Dashes", "Arrowheads", "Line Caps"]),
    // fork(pixel-effects): the pixel effects (docs/fork/pixel-effects.md)
    aka("filter.stylize.hrSmartGlow", &["Neon", "Bloom", "Fog Glow", "Glare", "Light Streak", "Streaks", "Star Glow", "Starburst", "Star Filter", "Anamorphic Streak", "Diffusion", "Mist Filter", "Dreamy Glow", "Halation", "Film Halation"]),
    aka("filter.render.hrLensFlare", &["Flare", "Lens Flares", "Anamorphic Flare", "Light Flare"]),
    aka("filter.render.hrVolumetricLight", &["Light Rays", "God Rays", "Sun Rays", "Light Shafts", "Volumetric Fog"]),
    aka("filter.render.hrRimLight", &["Back Light", "Edge Light", "Light Wrap"]),
    aka("filter.render.hrLightLeak", &["Light Leaks", "Film Burn", "Film Leak", "Prism", "Prism Light", "Rainbow Flare", "Lens Leak"]),
    aka("filter.render.hrBokeh", &["Bokeh Lights", "Bokeh Overlay", "Light Orbs", "Orbs", "Defocus Lights", "Sparkles"]),
    aka("filter.render.hrFractalNoise", &["Turbulent Noise", "Noise Texture", "Perlin Noise", "Turbulence", "Procedural Noise", "Fractal Clouds", "fBm"]),
    aka("filter.stylize.hrExtrude", &["3D Extrude", "3D Text", "3D", "Extrude & Bevel", "Block Shadow", "Long Shadow", "Depth", "Isometric", "Solidify"]),
    aka("filter.render.hrDust", &["Dust Particles", "Floating Dust", "Particles", "Specks", "Film Dust", "Dust Overlay", "Snow"]),
    // Magnus's name for Lighting Effects (UPSTREAM.md › Light effects review, 2026-12-19)
    named("filter.render.lightingEffects", "Studio Lights", &["Lighting Effects", "Lights", "Spotlight", "Spot Light", "Point Light", "Light Rig", "Stage Lights", "Lighting"]),
    aka("filter.sharpen.hrTonalContrast", &["Clarity", "Structure", "Local Contrast"]),
    // fork(live-effects): the adjustments, now effects (UPSTREAM.md › Adjustments are live effects). Desaturate and
    // Auto Tone/Contrast/Color are no rows of their own: Hue/Saturation and the Levels/Curves Auto button.
    aka("image.adjustments.hueSaturation", &["Desaturate", "HSL", "Hue", "Saturation"]),
    aka("image.adjustments.levels", &["Auto Tone", "Auto Contrast", "Auto Color", "Input Levels"]),
    aka("image.adjustments.curves", &["Tone Curve", "RGB Curves", "Auto Tone", "Auto Contrast", "Auto Color"]),
    aka("image.adjustments.colorLookup", &["LUT", "3D LUT", "Color Grade", "Look"]),
    aka("image.adjustments.blackWhite", &["Black and White", "Monochrome", "Grayscale"]),
    // The one Blur (Gaussian Blur's id). Each of its types is a Search row of its own, with the
    // other names in BLUR_TYPES; these find the Blur itself.
    named("filter.blur.gaussianBlur", "Blur", &["Blur Gallery", "Soften", "Compound Blur"]),
    aka("filter.retro.hrDither", &["1-Bit", "Pixel Art", "Ordered Dither", "Bitmap Look"]),
    aka("filter.retro.hrScanlines", &["CRT", "Retro TV", "Interlace"]),
    // fork(pixel-effects): UPSTREAM.md › Camera and retro effects
    aka("filter.camera.hrChromaticAberration", &["RGB Split", "Color Fringe", "Fringing", "Lens Fringe", "Channel Shift", "Prism"]),
    aka("filter.camera.hrVignette", &["Lens Vignette", "Post-Crop Vignette", "Dark Corners", "Edge Burn"]),
    aka("filter.camera.hrFilmGrain", &["Grain", "Add Grain", "Film Noise", "Film Look"]),
    aka("filter.retro.hrGlitch", &["Datamosh", "Data Mosh", "Digital Glitch", "Pixel Shift", "Signal Error"]),
    aka("filter.retro.hrVhs", &["VCR", "Tape", "Video Tape", "Analog Video", "Retro Video"]),
    aka("filter.retro.hrTextArt", &["ASCII", "ASCII Art", "Matrix", "Code Rain", "Character Art", "Text Mosaic", "Terminal"]),
    aka("filter.render.hrDepthFog", &["Fog", "Mist", "Haze", "Atmosphere", "Aerial Perspective", "Distance Fog", "Z-Depth Fog"]),
    // Distort (UPSTREAM.md › Distort effects): Ripple is part of Wave; ZigZag is shown as Pond Ripple
    aka("filter.distort.wave", &["Ripple", "Wave Warp", "Wavy", "Wiggle", "Undulate"]),
    named("filter.distort.zigZag", "Pond Ripple", &["ZigZag", "Zig Zag", "Water Ripple", "Water Drop", "Concentric Ripple", "Radial Ripple"]),
    aka("filter.distort.twirl", &["Swirl", "Twist", "Vortex", "Whirl"]),
    aka("filter.distort.pinch", &["Pucker", "Pucker & Bloat", "Bloat", "Punch"]),
    aka("filter.distort.spherize", &["Bulge", "Fisheye", "Sphere", "Lens Bulge", "Magnify"]),
    aka("filter.distort.polarCoordinates", &["Polar", "Tiny Planet", "Little Planet", "Polar Warp"]),
    aka("filter.distort.displace", &["Displacement Map", "Displace Map", "Texture Displace"]),
    aka("filter.distort.shear", &["Bend", "Curve Bend", "Shear Curve"]),
    // fork(pixel-effects): UPSTREAM.md › Puppet and Perspective Warp effects
    aka("filter.distort.hrPuppetWarp", &["Puppet Pin", "Puppet Tool", "Pin Warp", "Mesh Warp", "Mesh Deform", "Bend Tool"]),
    aka("filter.distort.hrPerspectiveWarp", &["Corner Pin", "Perspective Distort", "Perspective Transform", "Keystone", "Four Corner Pin"]),
    aka("filter.other.offset", &["Wrap Around", "Tile Offset", "Seamless Tile", "Motion Tile", "Pan Image"]),
    // Vector effects (UPSTREAM.md › More live vector effects)
    aka("vector.fx.symmetry", &["Mirror", "Reflect"]),
    aka("vector.fx.offsetPath", &["Offset", "Outline", "Inset", "Offset Paths"]),
    aka("vector.fx.latticeWarp", &["Warp", "Envelope Distort", "Mesh Warp"]),
    aka("vector.fx.trimPath", &["Trim Paths"]),
    aka("vector.fx.roughen", &["Wiggle Paths"]),
    aka("vector.fx.zigZag", &["Wave", "Zigzag"]),
    aka("vector.fx.roundCorners", &["Rounded Corners", "Fillet"]),
    aka("vector.fx.puckerBloat", &["Pucker", "Bloat"]),
    aka("vector.fx.repeat", &["Repeater", "Array"]),
    aka("vector.fx.blend", &["Morph", "Steps"]),
    aka("vector.fx.halftone", &["Color Halftone", "Dots"]),
    aka("vector.fx.lineFill", &["Engrave", "Hatching"]),
    aka("vector.fx.scribble", &["Scribble", "Sketch"]),
    aka("vector.fx.copyShape", &["Replace Shape", "Symbol"]),
    // Found by Search without a menu place (UPSTREAM.md › Every feature in Search)
    aka(
        "image.aiUpscale",
        &["Generative Upscale", "Super Resolution", "Super Zoom", "Super Scale", "Gigapixel", "Enlarge", "Enhance", "Upscale Image", "Increase Resolution"],
    ),
    aka("image.generativeFill", &["AI Fill", "Inpaint", "Generate"]),
    aka("layer.effects.applyAll", &["Expand Appearance", "Rasterize Effects", "Flatten Effects"]),
    aka("layer.effects.applyVector", &["Expand Appearance"]),
    aka("vector.paintInside", &["Draw Inside", "Clip Inside"]),
    aka("path.join", &["Join Paths", "Connect"]),
    aka("path.cutAtAnchors", &["Split Path", "Break"]),
    // fork(guides-fields-text): the px/mm switch
    aka("view.hrUnitPixels", &["Units", "Ruler Units", "Measurement Units", "px", "Unit Pixels"]),
    aka("view.hrUnitMillimeters", &["Units", "Ruler Units", "Measurement Units", "mm", "Millimetres", "Print Units"]),
    aka("view.hrPixelMode", &["Pixel Tools", "Raster Mode", "Pixel Persona"]),
    aka("view.hrVectorMode", &["Vector Tools", "Illustrator Mode", "Designer Persona"]),
    // Toolbar and tool switching (docs/fork/toolbar.md)
    aka("tools.hrToolList", &["All Tools", "Tool Picker", "Tool Switcher", "Quick Tools"]),
    aka("tool.nextInGroup", &["Cycle Tools", "Next Tool"]),
    aka("tool.previousInGroup", &["Previous Tool"]),
    aka("edit.toolbar", &["Customize Toolbar", "Edit Toolbar", "Toolbar Editor"]),
    aka("window.toggle.toolbar", &["Toolbar", "Tools Panel", "Show Toolbar"]),
    // fork(shell): Window and theme (docs/fork/shell.md)
    aka("view.darkenInterface", &["UI Brightness", "Darker UI", "Dark Mode", "Theme"]),
    aka("view.lightenInterface", &["UI Brightness", "Lighter UI", "Theme"]),
    aka("file.new", &["New Document", "New File", "New Canvas", "New Tab", "Home"]),
    // Linked Duplicate (UPSTREAM.md › Linked Duplicate)
    aka("layer.hrLinkedDuplicate", &["Instance", "Create Instance", "Symbol", "Linked Copy", "Linked Data", "Clone", "Component"]),
    aka("layer.hrUnlinkShape", &["Make Single User", "Detach Instance", "Break Link to Symbol", "Detach"]),
    named("layer.hrLinkFollow", "Reset Position", &["Follow Position", "Reset Instance"]),
    // Artboards (docs/fork/artboards.md): the active artboard is the canvas, so Canvas Size is Artboard Size
    named("image.canvasSize", "Artboard Size…", &["Canvas Size", "Artboard Options", "Resize Artboard", "Frame Size"]),
    aka("window.panel.artboards", &["Frames", "Pages", "Boards"]),
    aka("view.hrFitAllArtboards", &["Fit All in Window", "Zoom to Fit All", "Show All Artboards"]),
    // Reset Transform (UPSTREAM.md › Reset Transform and turned box)
    aka("layer.smartObjects.resetTransform", &["Reset Image", "Reset Rotation", "Reset Scale", "Original Size", "Restore Original"]),
    // Smart Objects, import and export (docs/fork/smart-objects-io.md)
    aka("file.saveAs", &["Save as PDF", "Export PDF", "PDF Options", "Print PDF Scale", "PDF/X", "PDF/X-4", "PDF/X-1a", "Press Quality", "High Quality Print", "Adobe PDF Preset"]),
    aka("file.export.artboardsToPdf", &["Multi-page PDF", "PDF Presentation", "Export All Artboards to PDF"]),
    aka("file.export.exportAs", &["Export for Screens", "Export Artboards"]),
    aka("file.export.hrVector", &["Export SVG", "Save as SVG", "Export as SVG", "Export Illustrator", "Save as AI", "Export Paths"]),
    aka("edit.pasteSpecial.hrPasteAsSmartObject", &["Paste as Vector Smart Object", "Paste Smart Object"]),
    aka("edit.copyFullLayers", &["Copy Layers", "Copy Whole Layer", "Copy Uncropped"]),
    // fork(panels): layouts and Focus Mode (docs/fork/panels.md); Window › Workspace reads as layouts
    named("window.workspace.essentials", "Default", &["Essentials", "Default Workspace", "Default Layout"]),
    named("window.workspace.resetWorkspace", "Reset to Default", &["Reset Workspace", "Reset Layout", "Reset Panels"]),
    named("window.workspace.newWorkspace", "Save as New Layout…", &["New Workspace", "Save Workspace", "Save Layout"]),
    named("window.workspace.deleteWorkspace", "Delete Layout…", &["Delete Workspace"]),
    named("window.workspace.lockWorkspace", "Lock Layout", &["Lock Workspace", "Lock Panels"]),
    aka("window.hrFocusMode", &["Zen Mode", "Distraction Free", "Hide Panels", "Hide UI", "Toggle UI", "Clean Screen"]),
    // fork(brushes): the brush panels by other apps' names (docs/fork/brushes.md)
    aka("window.panel.brushes", &["Brush Library", "Brush Presets", "Brush Preset Picker"]),
    aka("window.panel.brushSettings", &["Brush Studio", "Brush Editor", "Brush Engine", "Brush Options"]),
    // Tools, by their `tools.select.*` id: what Illustrator, Figma, Affinity or Procreate call them
    aka("tools.select.move", &["Selection Tool"]),
    aka("tools.select.hand", &["Pan"]),
    aka("tools.select.rotateView", &["Rotate Canvas"]),
    aka("tools.select.remove", &["AI Remove", "Content-Aware Remove", "Object Removal"]),
    // fork(ai-selection): AI selection by other apps' names (docs/fork/ai-selection.md)
    aka("tools.select.objectSelection", &["AI Select", "Smart Select", "Magic Select", "Segment Anything"]),
    aka("select.subject", &["Select Object", "Subject Selection", "Auto Select Subject"]),
    aka("layer.removeBackground", &["Remove BG", "Background Remover", "Cut Out Subject", "Lift Subject"]),
    aka("tools.select.vectorEraser", &["Path Eraser", "Erase Shape"]),
    // fork(vector-tools): the other vector tools (docs/fork/vector-tools.md)
    aka("tools.select.shapeBuilder", &["Combine Tool", "Merge Tool"]),
    aka("tools.select.scissors", &["Split Path Tool", "Cut Path Tool"]),
    aka("tools.select.width", &["Variable Width Stroke", "Width Point", "Stroke Width Tool", "Taper Stroke", "Pressure Tool"]),
    aka("vector.lineToStroke", &["Convert Line to Path"]),
    aka("tools.select.vectorPencil", &["Freehand", "Pencil (Vector)"]),
    aka("tools.select.smooth", &["Smooth Path", "Simplify Brush"]),
    aka("tools.select.knife", &["Cut Tool", "Knife Cut"]),
    aka("tools.select.reflect", &["Mirror Tool", "Flip Tool"]),
    aka("tools.select.shear", &["Skew", "Skew Tool"]),
    // fork(image-trace): Image Trace, Simplify and Smooth (docs/fork/image-trace.md)
    aka("image.trace", &["Live Trace", "Vectorize", "Vectorise", "Trace Bitmap", "Auto Trace", "Convert to Vector"]),
    aka("window.panel.imageTrace", &["Trace Panel", "Live Trace Panel"]),
    // fork(transform): Blender, After Effects and Illustrator names
    aka("window.panel.transform", &["N Panel", "Sidebar Transform", "Location", "Position", "Rotation", "Scale", "Dimensions", "Pivot", "Origin", "Anchor Point"]),
    aka("vector.simplify", &["Simplify Path", "Reduce Points", "Remove Points"]),
    aka("vector.smooth", &["Smooth Path", "Smooth Curves"]),
    // fork(colour): the picker tools (docs/fork/colour.md)
    aka("tools.select.stylePicker", &["Copy Appearance", "Paste Style", "Format Painter", "Match Style"]),
    aka("tools.select.swatchPicker", &["Add Swatch from Image", "Sample to Swatches", "Palette Picker"]),
    // fork(guides-fields-text): guides and type (docs/fork/guides-fields-text.md)
    aka("view.newBleedGuide", &["Bleed", "Document Bleed", "Print Bleed", "Trim Guides", "Trim Marks"]),
    aka("view.editSelectedGuides", &["Edit Guide", "Guide Position", "Guide Options"]),
    aka("type.convertToPointText", &["Point Type", "Convert to Point Type", "Auto Width", "Artistic Text"]),
    aka("type.convertToParagraphText", &["Area Type", "Convert to Area Type", "Text Box", "Fixed Width", "Frame Text"]),
    // fork(guides-fields-text): Grid overlays (docs/fork/guides-fields-text.md)
    aka("view.show.grid", &["Grid Overlays", "Composition Guides", "Overlays", "Guides Overlay", "Proportional Grid"]),
    aka("view.overlay.thirds", &["Rule of Thirds", "Thirds Grid", "3x3 Grid", "Composition Grid", "Crosshatch"]),
    aka("view.overlay.center", &["Center Marker", "Crosshair", "Center Cross", "Centre Cross", "Center Guide"]),
    aka("view.overlay.centerDiagonal", &["Center Diagonal", "X Frame", "Diagonals"]),
    aka("view.overlay.diagonal", &["Diagonal Method", "Baroque Diagonal"]),
    aka("view.overlay.triangle", &["Golden Triangle", "Harmonious Triangles", "Triangle Overlay"]),
    aka("view.overlay.goldenRatio", &["Phi Grid", "Golden Section", "Golden Mean"]),
    aka("view.overlay.goldenSpiral", &["Fibonacci Spiral", "Golden Spiral", "Divine Proportion"]),
    aka("view.overlay.actionSafe", &["Safe Margins", "Safe Area", "Safe Zones", "Action Safe", "Safety Zone", "Overscan"]),
    aka("view.overlay.titleSafe", &["Title Safe", "Graphics Safe", "Text Safe", "Safe Margins"]),
    aka("view.overlays.frame", &["Aspect Ratio Guide", "Frame Guide", "Frame Lines", "Aspect Marker", "Passepartout", "Letterbox", "Crop Guide Overlay"]),
    aka("view.overlays.social", &["TikTok Safe Zone", "Reels Safe Zone", "Shorts Safe Zone", "Social Safe Zones", "Instagram Safe Zone"]),
    aka("view.overlays.image", &["Custom Overlay", "Image Overlay", "Template Overlay", "Overlay Tool"]),
];

fn feature(id: &str) -> Option<&'static Feature> {
    FEATURES.iter().find(|f| f.id == id)
}

/// The English label shown for command `id`, when [`FEATURES`] renames it.
pub(crate) fn english_id(id: &str) -> Option<&'static str> {
    feature(id).and_then(|f| f.name)
}

/// The other names Search finds command `id` by: [`FEATURES`]' aliases, then the engine's own
/// search keywords (Photoshop's names upstream keeps for agents, comma-separated).
pub(crate) fn aliases(id: &str) -> Vec<&'static str> {
    let ours = feature(id).map_or(&[][..], |f| f.aliases).iter().copied();
    let engine = photocraft_engine::commands::search_keywords(id)
        .into_iter()
        .flat_map(|k| k.split(", "))
        .map(str::trim)
        .filter(|w| !w.is_empty() && !w.contains(['(', '"']));
    let mut out: Vec<&'static str> = Vec::new();
    for w in ours.chain(engine) {
        if !out.iter().any(|o| o.eq_ignore_ascii_case(w)) {
            out.push(w);
        }
    }
    out
}

/// A renamed feature's code label, shown as text anywhere (a Layers row, a dialog title): its
/// [`FEATURES`] name. Labels several commands share are left to [`english_id`].
fn feature_label(s: &str) -> Option<&'static str> {
    use std::collections::HashMap;
    use std::sync::OnceLock;
    static MAP: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    let map = MAP.get_or_init(|| {
        let mut uses: HashMap<&str, usize> = HashMap::new();
        for c in photocraft_engine::command_specs() {
            *uses.entry(c.label).or_default() += 1;
        }
        let mut m = HashMap::new();
        for f in FEATURES {
            let (Some(name), Some(spec)) = (f.name, photocraft_engine::commands::find(f.id)) else { continue };
            if uses.get(spec.label).copied().unwrap_or(0) == 1 {
                m.insert(spec.label, name);
                // "Duplicate" alone is also the history step of a dragged copy, not the whole image.
                if f.id != "image.duplicate" {
                    m.insert(spec.label.trim_end_matches('…'), name.trim_end_matches('…'));
                }
            }
        }
        m
    });
    map.get(s).copied()
}

/// The English string shown instead of `s`, if it is renamed: a whole-string row of [`exact`]
/// first, then a renamed feature's label, else `s` with the words of [`WORDS`] replaced.
pub(crate) fn english(s: &str) -> Option<&'static str> {
    exact(s).or_else(|| feature_label(s)).or_else(|| words(s))
}

/// Words renamed inside any English UI text, in this order. Layer Style, Smart Filter and
/// Live Effect are Effects (UPSTREAM.md › Live Effects).
const WORDS: &[(&str, &str)] = &[("Layer Styles", "Effects"), ("Layer Style", "Effects"), ("Smart Filters", "Effects"), ("Smart Filter", "Effect"), ("Live Effect", "Effect")];

/// `s` with [`WORDS`] replaced, made once and kept (the UI's own fixed texts, so bounded).
fn words(s: &str) -> Option<&'static str> {
    if !WORDS.iter().any(|(from, _)| s.contains(from)) {
        return None;
    }
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock, PoisonError};
    static CACHE: OnceLock<Mutex<HashMap<String, &'static str>>> = OnceLock::new();
    let mut map = CACHE.get_or_init(Default::default).lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(v) = map.get(s) {
        return Some(v);
    }
    if map.len() >= 4096 {
        return None;
    }
    let v: &'static str = Box::leak(WORDS.iter().fold(s.to_owned(), |acc, (from, to)| acc.replace(from, to)).into_boxed_str());
    map.insert(s.to_owned(), v);
    Some(v)
}

/// Whole strings renamed. Shape layers are Vector layers (UPSTREAM.md › Shape is called Vector);
/// names of geometry (Custom Shape, Rectangle, Shape Blur, brush tip shape) keep "Shape".
fn exact(s: &str) -> Option<&'static str> {
    Some(match s {
        // Shape layer → Vector layer
        "Shape" => "Vector",
        "Shape Layer" => "Vector Layer",
        "Convert to Shape" => "Convert to Vector",
        "Rasterize Shape" => "Rasterize Vector",
        "New Shape Layer" => "New Vector Layer",
        "Edit Shape" => "Edit Vector",
        "Shape Layer Info" => "Vector Layer Info",
        "Make Shape from Path" => "Make Vector from Path",
        "Path to Shape" => "Path to Vector",
        "Shape to Path" => "Vector to Path",
        "Pasted Shape" => "Pasted Vector",
        "Filter for shape layers" => "Filter for vector layers",
        "Path and Shape Layer need SVG on the clipboard" => "Path and Vector Layer need SVG on the clipboard",
        // The Smart Filter menu joined Effects (UPSTREAM.md › Live Effects)
        "Disable Smart Filters" => "Turn Off Layer's Effects",
        // The Effects list's shared mask is a Layer Mask too (Magnus 2026-12-12: one name)
        "Delete Filter Mask" => "Delete Layer Mask of All Effects",
        "Disable Filter Mask" => "Disable Layer Mask of All Effects",
        // The Filter menu is Effects (UPSTREAM.md › Effects menu layout)
        "Last Filter" => "Last Effect",
        // Magnus's name for the Effects menu's group Drop Shadow … Blending Options: kept as is,
        // not turned into "Effects" by WORDS (UPSTREAM.md › Effects menu layout)
        "Layer Styles" => "Layer Styles",
        // Every pixel mask is a Layer Mask, wherever it sits (UPSTREAM.md › One mask system)
        "Effect Mask" => "Layer Mask",
        "Effects Mask" => "Layer Mask",
        // One word for every "don't bring this up again" box (Magnus 2026-12-12)
        "Don't show again" => "Don't ask again",
        // fork(image-trace): Image Trace dialog fields whose key reads wrong as words
        "Ai Cleanup" => "AI Clean-Up",
        "Snap Curves To Lines" => "Snap Curves to Lines",
        _ => return None,
    })
}

/// The name a top-level menu shows. The Filter menu is called Effects, since every filter in it
/// adds a live Effect; inside, menu paths keep "Filter" (UPSTREAM.md › Effects menu).
pub(crate) fn top_menu(top: &str) -> &str {
    match top {
        "Filter" => "Effects",
        _ => top,
    }
}

/// The name a submenu shows, by its parent menu: Window › Workspace reads "Layouts", like
/// everything else about layouts (Magnus 2026-12-12). Code and menu paths keep "Workspace".
pub(crate) fn submenu<'a>(parent: Option<&str>, name: &'a str) -> &'a str {
    match (parent, name) {
        (Some("Window"), "Workspace") => "Layouts",
        _ => name,
    }
}

/// Every segment of a menu path as shown (translated, with [`submenu`]'s names).
pub(crate) fn shown_path(lang: crate::i18n::Lang, path: &[String]) -> Vec<String> {
    path.iter()
        .enumerate()
        .map(|(i, seg)| {
            let parent = i.checked_sub(1).and_then(|p| path.get(p)).map(String::as_str);
            crate::i18n::tr(lang, submenu(parent, seg)).to_string()
        })
        .collect()
}

/// One segment of an engine command's menu path: the Smart Filter menu joined Layer Style (shown
/// as Effects), so its commands land in the same submenu as the catalogue's rows.
pub(crate) fn menu_segment(s: &str) -> &str {
    match s {
        "Smart Filter" => "Layer Style",
        _ => s,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn layer_words_change_and_geometry_words_stay() {
        assert_eq!(super::english("Path to Shape"), Some("Path to Vector"));
        assert_eq!(super::english("Custom Shape Tool"), None);
        assert_eq!(super::english("Shape Blur…"), None);
    }

    #[test]
    fn every_feature_row_names_a_real_command() {
        for f in super::FEATURES {
            let known = photocraft_engine::commands::find(f.id).is_some()
                || crate::menu_catalog::CATALOG.iter().any(|r| r.3 == f.id)
                || photocraft_engine::shell_commands::TOOLS.iter().any(|t| t.0 == f.id)
                || photocraft_engine::shell_commands::SHELL_COMMANDS.iter().any(|c| c.0 == f.id); // the Pixel/Vector modes
            assert!(known, "{} is not a command", f.id);
        }
        assert!(super::aliases("filter.cameraRaw").contains(&"Camera Raw Filter"));
        for (key, _) in super::BLUR_TYPES {
            assert!(photocraft_engine::cmd::hr_blur::by_key(key).is_some(), "{key} is not a Blur type");
        }
        for t in photocraft_engine::cmd::hr_blur::TYPES {
            assert!(!super::blur_type_aliases(t.key).is_empty(), "{}: add its other names to BLUR_TYPES", t.key);
        }
        // A label two commands share is renamed only by id.
        assert_eq!(super::english("Blending Options…"), None);
        assert_eq!(super::english_id("layer.smartFilter.blendingOptions"), Some("Effect Blending Options…"));
    }

    #[test]
    fn effects_words_replace_upstream_names() {
        assert_eq!(super::english("Copy Layer Style"), Some("Copy Effects"));
        assert_eq!(super::english("Disable Smart Filters"), Some("Turn Off Layer's Effects"));
        assert_eq!(super::english("Smart Filter Options"), Some("Effect Options"));
        assert_eq!(super::english("Drop Shadow"), None);
        assert_eq!(super::top_menu("Filter"), "Effects");
        assert_eq!(super::top_menu("Layer"), "Layer");
        assert_eq!(super::submenu(Some("Window"), "Workspace"), "Layouts");
        assert_eq!(super::submenu(None, "Workspace"), "Workspace");
    }
}
