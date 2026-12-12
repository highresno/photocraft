//! fork(transform): non-destructive pixel layer transforms (UPSTREAM.md › Non-destructive layer transforms).
//!
//! A pixel layer that has been scaled, rotated, skewed or distorted keeps its original pixels
//! (`source`) plus the map from those pixels to the document (`map`). The layer's ordinary
//! content stays what it shows (the source rendered through the map), so every renderer, tool and
//! exporter keeps working on document-space pixels. The engine re-renders the content from the
//! source on the next transform (so scaling down and back up stays sharp) and writes edits made on
//! the content (painting, erasing, filters, moves) back into the source.

use photocraft_raster::Surface;

/// A pixel layer's original pixels and where they go.
#[derive(Clone, Debug, PartialEq)]
pub struct PixelXform {
    /// The original pixels, in their own space.
    pub source: Surface,
    /// Row-major 3×3 homography taking source pixel coordinates to document coordinates.
    pub map: [f64; 9],
    /// The content as it was when the source last matched it (shares its tiles): the engine
    /// compares the layer's content with this to find edits that still need writing back.
    pub rendered: Surface,
}

impl PixelXform {
    pub const IDENTITY: [f64; 9] = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];

    /// Whether the map is usable: finite, invertible and within the document's reach.
    pub fn valid(&self) -> bool {
        let m = &self.map;
        let det = m[0] * (m[4] * m[8] - m[5] * m[7]) - m[1] * (m[3] * m[8] - m[5] * m[6]) + m[2] * (m[3] * m[7] - m[4] * m[6]);
        m.iter().all(|v| v.is_finite() && v.abs() <= 1.0e7) && det.is_finite() && det.abs() > 1.0e-12
    }
}
