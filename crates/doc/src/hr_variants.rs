//! fork(generative-fill): the variants a Generative layer was given, kept with the layer so they are saved in
//! the file, follow Duplicate Layer and come back with undo (UPSTREAM.md › Fixes from the full app test).

use std::sync::Arc;

/// Most variants one layer keeps.
pub const MAX: usize = 8;
/// Largest encoded variant a file may bring: far above a 1.6-megapixel PNG.
pub const MAX_BYTES: usize = 64 << 20;

/// One run's variants, oldest first.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HrVariants {
    /// The run's seed: only variants of the run the layer shows belong to it.
    pub seed: u64,
    /// The model's pictures of the layer's crop, as PNG files.
    pub images: Vec<Arc<Vec<u8>>>,
}
