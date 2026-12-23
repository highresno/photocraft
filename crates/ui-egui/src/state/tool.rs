use super::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Tool {
    Move,
    Artboard,
    RectMarquee,
    EllipseMarquee,
    /// Selects one pixel row across the whole canvas at the clicked y (Photoshop's flyout only:
    /// no key, not in the ⇧M cycle).
    SingleRowMarquee,
    /// Selects one pixel column down the whole canvas at the clicked x.
    SingleColumnMarquee,
    Lasso,
    PolygonLasso,
    MagneticLasso,
    MagicWand,
    Crop,
    PerspectiveCrop,
    Eyedropper,
    ColorSampler,
    /// fork(colour): samples a colour like the Eyedropper and asks for a swatch name and folder
    /// (UPSTREAM.md › Swatch Picker tool).
    SwatchPicker,
    /// fork(colour): copies a vector object's fill and stroke onto the selection, like Illustrator's
    /// Eyedropper on objects (UPSTREAM.md › Style Picker tool).
    StylePicker,
    Ruler,
    Note,
    Count,
    Brush,
    Pencil,
    MixerBrush,
    ColorReplacement,
    Eraser,
    BackgroundEraser,
    MagicEraser,
    Gradient,
    PaintBucket,
    Type,
    VerticalType,
    /// Horizontal Type Mask: types a selection in the shape of the glyphs, no type layer.
    HorizontalTypeMask,
    VerticalTypeMask,
    Hand,
    RotateView,
    Zoom,
    Remove,
    SpotHealing,
    Healing,
    Patch,
    ContentAwareMove,
    RedEye,
    CloneStamp,
    PatternStamp,
    HistoryBrush,
    ArtHistoryBrush,
    Blur,
    Sharpen,
    Smudge,
    Dodge,
    Burn,
    Sponge,
    QuickSelection,
    ObjectSelection,
    Pen,
    FreeformPen,
    CurvaturePen,
    AddAnchorPoint,
    DeleteAnchorPoint,
    /// Converts an anchor between smooth and corner, and pulls handles out of a corner
    /// (Photoshop's Convert Point tool; also the Pen's ⌥ mode, `direct_select.rs`).
    ConvertPoint,
    PathSelection,
    DirectSelection,
    /// fork(vector-tools): merges and deletes the areas where vector shapes overlap, by dragging across them
    /// (Vector's / Illustrator's Shape Builder; UPSTREAM.md › Shape Builder tool).
    ShapeBuilder,
    /// fork(vector-tools): cuts a path at the clicked point (Vector's / Illustrator's Scissors;
    /// UPSTREAM.md › Scissors tool).
    Scissors,
    /// fork(vector-tools): makes a stroke wider or narrower along its path (UPSTREAM.md › Width tool).
    Width,
    /// fork(vector-tools): Illustrator-style vector tools (UPSTREAM.md › Illustrator-style vector tools): a
    /// freehand Pencil that makes smooth vector shapes and continues open ones.
    #[serde(alias = "VectorBrush")] // fork(vector-tools): the retired Vector Brush, as it was saved
    VectorPencil,
    /// fork: smooths the part of the selected shapes it is dragged over.
    Smooth,
    /// fork: cuts filled shapes apart along a freehand drag (⌥ straight).
    Knife,
    /// fork: erases the area under a round brush from vector shapes.
    VectorEraser,
    /// fork: rotates the selection about a reference point (click to set it, drag to rotate).
    Rotate,
    /// fork: mirrors the selection across an axis through a reference point.
    Reflect,
    /// fork: scales the selection about a reference point.
    Scale,
    /// fork: shears (skews) the selection about a reference point.
    Shear,
    Rectangle,
    EllipseShape,
    Triangle,
    Polygon,
    /// The shape flyout's Star Tool (#11377): a live polygon shape with a star ratio.
    Star,
    Line,
    CustomShape,
    Slice,
    SliceSelect,
    Frame,
}

impl Tool {
    pub const ALL: [Tool; 82] = [
        Tool::Move,
        Tool::Artboard,
        Tool::RectMarquee,
        Tool::EllipseMarquee,
        Tool::SingleRowMarquee,
        Tool::SingleColumnMarquee,
        Tool::Lasso,
        Tool::PolygonLasso,
        Tool::MagneticLasso,
        Tool::MagicWand,
        Tool::Crop,
        Tool::PerspectiveCrop,
        Tool::Eyedropper,
        Tool::ColorSampler,
        Tool::SwatchPicker, // fork(colour)
        Tool::StylePicker,  // fork(colour)
        Tool::Ruler,
        Tool::Note,
        Tool::Count,
        Tool::Brush,
        Tool::Pencil,
        Tool::ColorReplacement,
        Tool::MixerBrush,
        Tool::Eraser,
        Tool::BackgroundEraser,
        Tool::MagicEraser,
        Tool::Gradient,
        Tool::PaintBucket,
        Tool::Type,
        Tool::VerticalType,
        Tool::HorizontalTypeMask,
        Tool::VerticalTypeMask,
        Tool::Hand,
        Tool::RotateView,
        Tool::Zoom,
        Tool::SpotHealing,
        Tool::Remove,
        Tool::Healing,
        Tool::Patch,
        Tool::ContentAwareMove,
        Tool::RedEye,
        Tool::CloneStamp,
        Tool::PatternStamp,
        Tool::HistoryBrush,
        Tool::ArtHistoryBrush,
        Tool::Blur,
        Tool::Sharpen,
        Tool::Smudge,
        Tool::Dodge,
        Tool::Burn,
        Tool::Sponge,
        Tool::QuickSelection,
        Tool::ObjectSelection,
        Tool::Pen,
        Tool::FreeformPen,
        Tool::CurvaturePen,
        Tool::AddAnchorPoint,
        Tool::DeleteAnchorPoint,
        Tool::ConvertPoint,
        Tool::PathSelection,
        Tool::DirectSelection,
        Tool::ShapeBuilder, // fork(vector-tools)
        Tool::Scissors,     // fork(vector-tools)
        Tool::Width,        // fork(vector-tools)
        Tool::VectorPencil, // fork(vector-tools): Illustrator-style vector tools
        Tool::Smooth,       // fork
        Tool::Knife,        // fork
        Tool::VectorEraser, // fork
        Tool::Rotate,       // fork
        Tool::Reflect,      // fork
        Tool::Scale,        // fork
        Tool::Shear,        // fork
        Tool::Rectangle,
        Tool::EllipseShape,
        Tool::Triangle,
        Tool::Polygon,
        Tool::Star,
        Tool::Line,
        Tool::CustomShape,
        Tool::Slice,
        Tool::SliceSelect,
        Tool::Frame,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Tool::Move => "Move Tool",
            Tool::Artboard => "Artboard Tool",
            Tool::RectMarquee => "Rectangular Marquee Tool",
            Tool::EllipseMarquee => "Elliptical Marquee Tool",
            Tool::SingleRowMarquee => "Single Row Marquee Tool",
            Tool::SingleColumnMarquee => "Single Column Marquee Tool",
            Tool::Brush => "Brush Tool",
            Tool::Pencil => "Pencil Tool",
            Tool::MixerBrush => "Mixer Brush Tool",
            Tool::ColorReplacement => "Color Replacement Tool",
            Tool::Eraser => "Eraser Tool",
            Tool::BackgroundEraser => "Background Eraser Tool",
            Tool::MagicEraser => "Magic Eraser Tool",
            Tool::Eyedropper => "Eyedropper Tool",
            Tool::ColorSampler => "Color Sampler Tool",
            Tool::SwatchPicker => "Swatch Picker Tool", // fork(colour)
            Tool::StylePicker => "Style Picker Tool",   // fork(colour)
            Tool::Ruler => "Ruler Tool",
            Tool::Note => "Note Tool",
            Tool::Count => "Count Tool",
            Tool::Lasso => "Lasso Tool",
            Tool::PolygonLasso => "Polygonal Lasso Tool",
            Tool::MagneticLasso => "Magnetic Lasso Tool",
            Tool::MagicWand => "Magic Wand Tool",
            Tool::Crop => "Crop Tool",
            Tool::PerspectiveCrop => "Perspective Crop Tool",
            Tool::Slice => "Slice Tool",
            Tool::SliceSelect => "Slice Select Tool",
            Tool::Frame => "Frame Tool",
            Tool::Gradient => "Gradient Tool",
            Tool::PaintBucket => "Paint Bucket Tool",
            Tool::Type => "Horizontal Type Tool",
            Tool::VerticalType => "Vertical Type Tool",
            Tool::HorizontalTypeMask => "Horizontal Type Mask Tool",
            Tool::VerticalTypeMask => "Vertical Type Mask Tool",
            Tool::Hand => "Hand Tool",
            Tool::RotateView => "Rotate View Tool",
            Tool::Zoom => "Zoom Tool",
            Tool::Remove => "Remove Tool",
            Tool::SpotHealing => "Spot Healing Brush Tool",
            Tool::Healing => "Healing Brush Tool",
            Tool::Patch => "Patch Tool",
            Tool::ContentAwareMove => "Content-Aware Move Tool",
            Tool::RedEye => "Red Eye Tool",
            Tool::CloneStamp => "Clone Stamp Tool",
            Tool::PatternStamp => "Pattern Stamp Tool",
            Tool::HistoryBrush => "History Brush Tool",
            Tool::ArtHistoryBrush => "Art History Brush Tool",
            Tool::Blur => "Blur Tool",
            Tool::Sharpen => "Sharpen Tool",
            Tool::Smudge => "Smudge Tool",
            Tool::Dodge => "Dodge Tool",
            Tool::Burn => "Burn Tool",
            Tool::Sponge => "Sponge Tool",
            Tool::QuickSelection => "Quick Selection Tool",
            Tool::ObjectSelection => "Object Selection Tool",
            Tool::Pen => "Pen Tool",
            Tool::FreeformPen => "Freeform Pen Tool",
            Tool::CurvaturePen => "Curvature Pen Tool",
            Tool::AddAnchorPoint => "Add Anchor Point Tool",
            Tool::DeleteAnchorPoint => "Delete Anchor Point Tool",
            Tool::ConvertPoint => "Convert Point Tool",
            Tool::PathSelection => "Path Selection Tool",
            Tool::DirectSelection => "Direct Selection Tool",
            Tool::ShapeBuilder => "Shape Builder Tool", // fork(vector-tools)
            Tool::Scissors => "Scissors Tool",          // fork(vector-tools)
            Tool::Width => "Width Tool",                // fork(vector-tools)
            Tool::VectorPencil => "Vector Pencil Tool", // fork(vector-tools): Illustrator-style vector tools
            Tool::Smooth => "Smooth Tool",
            Tool::Knife => "Knife Tool",
            Tool::VectorEraser => "Vector Eraser Tool",
            Tool::Rotate => "Rotate Tool",
            Tool::Reflect => "Reflect Tool",
            Tool::Scale => "Scale Tool",
            Tool::Shear => "Shear Tool",
            Tool::Rectangle => "Rectangle Tool",
            Tool::EllipseShape => "Ellipse Tool",
            Tool::Triangle => "Triangle Tool",
            Tool::Polygon => "Polygon Tool",
            Tool::Star => "Star Tool",
            Tool::Line => "Line Tool",
            Tool::CustomShape => "Custom Shape Tool",
        }
    }
    pub fn is_type(self) -> bool {
        matches!(self, Self::Type | Self::VerticalType | Self::HorizontalTypeMask | Self::VerticalTypeMask)
    }
    /// The Type Mask tools: their text becomes a selection on commit.
    pub fn is_type_mask(self) -> bool {
        matches!(self, Self::HorizontalTypeMask | Self::VerticalTypeMask)
    }
    /// Type tools that lay text out vertically.
    pub fn is_vertical_type(self) -> bool {
        matches!(self, Self::VerticalType | Self::VerticalTypeMask)
    }

    /// Retouching and painting tools that stroke with the brush (share the brush cursor and chip).
    pub fn is_brushlike(self) -> bool {
        matches!(
            self,
            Tool::Brush
                | Tool::Pencil
                | Tool::MixerBrush
                | Tool::ColorReplacement
                | Tool::Eraser
                | Tool::BackgroundEraser
                | Tool::Remove
                | Tool::SpotHealing
                | Tool::Healing
                | Tool::CloneStamp
                | Tool::PatternStamp
                | Tool::HistoryBrush
                | Tool::ArtHistoryBrush
                | Tool::Blur
                | Tool::Sharpen
                | Tool::Smudge
                | Tool::Dodge
                | Tool::Burn
                | Tool::Sponge
        )
    }
    /// Photoshop default single-key shortcut (`'\0'` = none, e.g. the Blur group).
    pub fn key(self) -> char {
        match self {
            Tool::Move => 'V',
            Tool::Artboard => '\0', // fork(toolbar): V is only Move (UPSTREAM.md › A tool key always picks the main tool)
            Tool::RectMarquee | Tool::EllipseMarquee => 'M',
            Tool::Brush | Tool::Pencil | Tool::MixerBrush | Tool::ColorReplacement => 'B',
            Tool::Eraser | Tool::BackgroundEraser | Tool::MagicEraser => 'E',
            Tool::Eyedropper | Tool::ColorSampler | Tool::SwatchPicker | Tool::StylePicker | Tool::Ruler | Tool::Note | Tool::Count => 'I', // fork(colour): + Swatch Picker, Style Picker
            Tool::Lasso | Tool::PolygonLasso | Tool::MagneticLasso => 'L',
            Tool::MagicWand => 'W',
            Tool::Crop | Tool::PerspectiveCrop | Tool::Slice | Tool::SliceSelect => 'C',
            Tool::Frame => 'K',
            Tool::Gradient | Tool::PaintBucket => 'G',
            Tool::Type | Tool::VerticalType | Tool::HorizontalTypeMask | Tool::VerticalTypeMask => 'T',
            Tool::Hand => 'H',
            Tool::RotateView => 'R',
            Tool::Zoom => 'Z',
            Tool::Remove | Tool::SpotHealing | Tool::Healing | Tool::Patch | Tool::ContentAwareMove | Tool::RedEye => 'J',
            Tool::CloneStamp | Tool::PatternStamp => 'S',
            Tool::HistoryBrush | Tool::ArtHistoryBrush => 'Y',
            Tool::Blur | Tool::Sharpen | Tool::Smudge => '\0',
            Tool::ShapeBuilder | Tool::Scissors | Tool::Width => '\0', // fork(vector-tools): no key of their own
            // fork(toolbar): no keys yet (one key set for every mode; Magnus decides them later).
            Tool::VectorPencil | Tool::Smooth | Tool::Knife | Tool::VectorEraser | Tool::Rotate | Tool::Reflect | Tool::Scale | Tool::Shear => '\0',
            // In the Marquee flyout, but M cycles only the Rectangular and Elliptical Marquee.
            Tool::SingleRowMarquee | Tool::SingleColumnMarquee => '\0',
            Tool::Dodge | Tool::Burn | Tool::Sponge => 'O',
            Tool::QuickSelection | Tool::ObjectSelection => 'W',
            Tool::Pen | Tool::FreeformPen | Tool::CurvaturePen => 'P',
            // In the Pen flyout, but P never reaches them.
            Tool::AddAnchorPoint | Tool::DeleteAnchorPoint | Tool::ConvertPoint => ' ',
            // fork(toolbar): A is only Direct Selection, as in Illustrator; Move covers Path Selection's job (UPSTREAM.md › A tool key always picks the main tool).
            Tool::DirectSelection => 'A',
            Tool::PathSelection => '\0',
            Tool::Rectangle | Tool::EllipseShape | Tool::Triangle | Tool::Polygon | Tool::Star | Tool::Line | Tool::CustomShape => 'U',
        }
    }
    /// Glyph drawn in the toolbar (vector icons come later).
    pub fn glyph(self) -> &'static str {
        match self {
            Tool::Move => "✥",
            Tool::RectMarquee => "⬚",
            Tool::EllipseMarquee => "◌",
            Tool::Brush => "🖌",
            Tool::MixerBrush => "🖌",
            Tool::Eraser => "⌫",
            Tool::Eyedropper => "💧",
            Tool::ColorSampler => "◎",
            Tool::Lasso | Tool::PolygonLasso | Tool::MagneticLasso => "L",
            Tool::MagicWand => "W",
            Tool::Crop => "C",
            Tool::Gradient | Tool::PaintBucket => "G",
            Tool::Type | Tool::VerticalType | Tool::HorizontalTypeMask | Tool::VerticalTypeMask => "T",
            Tool::Hand => "✋",
            Tool::RotateView => "🧭",
            Tool::Zoom => "🔍",
            _ => "•",
        }
    }
    pub fn from_name(s: &str) -> Option<Tool> {
        let n = s.to_ascii_lowercase().replace([' ', '_', '-'], "");
        Tool::ALL.into_iter().find(|t| {
            let a = format!("{t:?}").to_ascii_lowercase();
            n == a || n == a.replace("marquee", "") || n == t.label().to_ascii_lowercase().replace(' ', "")
        })
    }
}
