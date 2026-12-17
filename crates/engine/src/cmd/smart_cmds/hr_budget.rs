//! fork(live-effects): how much memory the Effects caches may hold, from the computer's RAM
//! (UPSTREAM.md › Effect caches sized by RAM).
//!
//! The rendered stages ([`super::stack_cache`]), the partial re-render memory
//! ([`super::hr_incremental`]) and the pictures under Adjustment Layers
//! (`fx_layer_cmds::hr_below_memo`) used fixed sizes made for a small machine: on a big one a few
//! 24 MP layers with long Effects lists pushed each other out and rendered again from nothing.
//! Each now gets a share of the RAM, never below its old size and never past a ceiling.
//! `PHOTOCRAFT_RAM_MB` simulates another machine (`crate::memory::physical_memory`).

const GB: usize = 1 << 30;

/// `share` of the RAM (1/`share`), within `[floor, ceiling]`; `floor` when the RAM is unknown.
fn of_ram(share: usize, floor: usize, ceiling: usize) -> usize {
    crate::memory::physical_memory()
        .and_then(|b| usize::try_from(b).ok())
        .map_or(floor, |ram| (ram / share.max(1)).clamp(floor, ceiling.max(floor)))
}

/// Rendered stages: 1/16 of the RAM, 768 MB to 6 GB.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn stages() -> usize {
    of_ram(16, 768 << 20, 6 * GB)
}
#[cfg(target_arch = "wasm32")]
pub(crate) fn stages() -> usize {
    256 << 20
}

/// Partial re-render memory: 1/8 of the RAM, 3 GB to 12 GB.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn incremental() -> usize {
    of_ram(8, 3 * GB, 12 * GB)
}
#[cfg(target_arch = "wasm32")]
pub(crate) fn incremental() -> usize {
    256 << 20
}

/// Pictures under Adjustment Layers: 1/32 of the RAM, 400 MB to 3 GB.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn below() -> usize {
    of_ram(32, 400 << 20, 3 * GB)
}
#[cfg(target_arch = "wasm32")]
pub(crate) fn below() -> usize {
    128 << 20
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_bigger_machine_never_gets_less_than_the_old_sizes() {
        assert!(super::stages() >= 768 << 20);
        assert!(super::incremental() >= 3 << 30);
        assert!(super::of_ram(8, 10, 5) == 10, "a ceiling under the floor keeps the floor");
    }
}
