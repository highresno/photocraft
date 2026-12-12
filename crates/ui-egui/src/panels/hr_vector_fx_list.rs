//! fork(vector-effects): the ONE list of live vector effects (UPSTREAM.md › Feature names and search aliases).
//!
//! Every place that lists vector effects (the Effects menu's Vector Effects tab, the icons in the
//! Layers rows) reads this list, in this order. A row holds only the command id (the code name),
//! its icon and its menu group: the name shown is the engine command's label, renamed (and given
//! search aliases) in `hr_labels::FEATURES`, so a name is never written here. A new vector effect
//! is one row here plus its engine command.

use photocraft_engine::cmd::hr_vector_fx::more;
use photocraft_engine::cmd::hr_vector_fx::{OFFSET, SYMMETRY};

/// The menu group a vector effect is listed in; a separator goes between groups.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Group {
    /// Effects on the outline itself (Symmetry, Offset Path).
    Path,
    /// Bending everything (Lattice Warp).
    Warp,
    /// Changes to the shapes (Trim Path, Roughen, …, Copy Shape).
    Shape,
    /// Patterns of real shapes in the fill (Halftone, Line Fill, Scribble Fill).
    Fill,
}

/// One vector effect: command id, icon, menu group.
pub(crate) struct VectorEffect {
    pub command: &'static str,
    pub icon: &'static str,
    pub group: Group,
}

const fn fx(command: &'static str, icon: &'static str, group: Group) -> VectorEffect {
    VectorEffect { command, icon, group }
}

/// Every live vector effect, in menu order.
pub(crate) const VECTOR_EFFECTS: &[VectorEffect] = &[
    fx(SYMMETRY, "symmetry-vertical", Group::Path),
    fx(OFFSET, "path-op-outline", Group::Path),
    fx(more::LATTICE, "grid-3x3", Group::Warp),
    fx(more::TRIM, "path-op-trim", Group::Shape),
    fx(more::ROUGHEN, "spline", Group::Shape),
    fx(more::WAVE, "chart-spline", Group::Shape),
    fx(more::ROUND, "circle", Group::Shape),
    fx(more::PUCKER, "star", Group::Shape),
    fx(more::TWIST, "rotate-cw", Group::Shape),
    fx(more::REPEAT, "blocks", Group::Shape),
    fx(more::BLEND, "blend", Group::Shape),
    fx(more::COPY, "copy", Group::Shape),
    fx(more::HALFTONE, "circle-dot", Group::Fill),
    fx(more::LINES, "scan-line", Group::Fill),
    fx(more::SCRIBBLE, "pencil", Group::Fill),
];

/// Whether `command` is a live vector effect.
pub(crate) fn contains(command: &str) -> bool {
    VECTOR_EFFECTS.iter().any(|e| e.command == command)
}

/// The icon of vector effect `command`.
pub(crate) fn icon(command: &str) -> &'static str {
    VECTOR_EFFECTS.iter().find(|e| e.command == command).map_or("vector-shape", |e| e.icon)
}

/// The English name of `command` as the code knows it (its engine label); shown through `tl!`,
/// which applies Magnus's names.
pub(crate) fn code_label(command: &str) -> &'static str {
    photocraft_engine::commands::find(command).map_or("Vector Effect", |c| c.label)
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_vector_effect_command_is_listed_once() {
        use photocraft_engine::cmd::hr_vector_fx::more;
        let mut all: Vec<&str> = more::COMMANDS.to_vec();
        all.extend([super::SYMMETRY, super::OFFSET]);
        for c in &all {
            assert_eq!(super::VECTOR_EFFECTS.iter().filter(|e| e.command == *c).count(), 1, "{c}");
            assert!(photocraft_engine::commands::find(c).is_some(), "{c} has no command");
        }
        assert_eq!(super::VECTOR_EFFECTS.len(), all.len());
    }
}
