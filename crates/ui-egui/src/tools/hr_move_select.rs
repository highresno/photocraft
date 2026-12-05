//! fork: Move tool like Vector's Selection tool (UPSTREAM.md › Move tool transform box).
//!
//! Auto-Select picks the outermost group by default, as a click in Vector or Illustrator selects
//! the whole group. A double-click on a layer inside a group then selects that layer by itself,
//! the way a double-click enters the group there.

use serde_json::json;

use crate::PhotocraftApp;

/// A Move-tool double-click at document point `d`: when Auto-Select picks groups and the layer
/// under the pointer sits in one, select that layer alone. True when it did.
pub(crate) fn double_click(app: &mut PhotocraftApp, d: [f64; 2]) -> bool {
    if !app.ui.tool_options.move_auto_select || app.ui.tool_options.move_target != "group" {
        return false;
    }
    let probe = |app: &mut PhotocraftApp, target: &str| {
        app.run("layer.pickAt", json!({"x": d[0], "y": d[1], "target": target, "select": false, "moveAutoSelect": true}))
            .ok()
            .and_then(|v| v["layer"].as_u64())
    };
    let (Some(layer), Some(group)) = (probe(app, "layer"), probe(app, "group")) else { return false };
    if layer == group {
        return false;
    }
    app.run("layer.pickAt", json!({"x": d[0], "y": d[1], "target": "layer", "mode": "replace", "moveAutoSelect": true})).is_ok()
}
