//! fork(search-names): the original's commands that have no menu place (keys, panel buttons, tool
//! steps) in the command search (UPSTREAM.md › Fixes from the full app test).
//!
//! What a person would look for by name is in [`LISTED`], with the place its row shows. The rest is
//! in [`LEFT_OUT`], by id or id prefix, each with the reason. A test checks that every command is in
//! one of the two, so an upstream sync can't add a feature Search doesn't find.

/// Commands listed in Search: id and the place shown after the name.
pub(crate) const LISTED: &[(&str, &[&str])] = &[
    // Brush and colours (keys only)
    ("tools.increaseBrushSize", &["Brush"]),
    ("tools.decreaseBrushSize", &["Brush"]),
    ("tools.increaseBrushHardness", &["Brush"]),
    ("tools.decreaseBrushHardness", &["Brush"]),
    ("tools.nextBrush", &["Brush"]),
    ("tools.previousBrush", &["Brush"]),
    ("tools.firstBrush", &["Brush"]),
    ("tools.lastBrush", &["Brush"]),
    ("brush.mixer.load", &["Mixer Brush"]),
    ("brush.mixer.clean", &["Mixer Brush"]),
    ("brush.mixer.autoLoad", &["Mixer Brush"]),
    ("brush.mixer.autoClean", &["Mixer Brush"]),
    ("brush.mixer.sampleAllLayers", &["Mixer Brush"]),
    ("paint.symmetryDisable", &["Brush"]),
    ("tools.defaultColors", &["Colors"]),
    ("tools.swapColors", &["Colors"]),
    ("edit.fillForeground", &["Edit"]),
    ("edit.fillBackground", &["Edit"]),
    ("edit.deleteAndFillSelection", &["Edit"]),
    ("edit.transform.againCopy", &["Edit", "Transform"]),
    // Type
    ("type.increaseSize", &["Type"]),
    ("type.decreaseSize", &["Type"]),
    ("type.increaseSizeMore", &["Type"]),
    ("type.decreaseSizeMore", &["Type"]),
    ("type.attachToPath", &["Type"]),
    ("type.detachFromPath", &["Type"]),
    ("type.createSelection", &["Type"]),
    ("type.characterStyle.new", &["Character Styles"]),
    ("type.paragraphStyle.new", &["Paragraph Styles"]),
    // History, channels, layer comps, paths (their panels)
    ("history.newSnapshot", &["History"]),
    ("history.newDocument", &["History"]),
    ("history.clear", &["History"]),
    ("history.options", &["History"]),
    ("channel.new", &["Channels"]),
    ("channel.duplicate", &["Channels"]),
    ("channel.delete", &["Channels"]),
    ("channel.newSpot", &["Channels"]),
    ("channel.mergeSpot", &["Channels"]),
    ("channel.split", &["Channels"]),
    ("channel.merge", &["Channels"]),
    ("select.loadLuminosity", &["Channels"]),
    ("layerComp.new", &["Layer Comps"]),
    ("layerComp.next", &["Layer Comps"]),
    ("layerComp.previous", &["Layer Comps"]),
    ("layerComp.update", &["Layer Comps"]),
    ("layerComp.duplicate", &["Layer Comps"]),
    ("layerComp.delete", &["Layer Comps"]),
    ("layerComp.restoreLastDocumentState", &["Layer Comps"]),
    ("path.toSelection", &["Paths"]),
    ("path.toShape", &["Paths"]),
    ("path.fill", &["Paths"]),
    ("path.stroke", &["Paths"]),
    ("path.delete", &["Paths"]),
    ("path.mergeShapeComponents", &["Paths"]),
    ("select.toWorkPath", &["Paths"]),
    ("path.style.copyFill", &["Vector"]),
    ("path.style.pasteFill", &["Vector"]),
    ("path.style.copyStroke", &["Vector"]),
    ("path.style.pasteStroke", &["Vector"]),
    // Layers and artboards
    ("layer.removeBackground", &["Contextual Task Bar"]),
    ("layer.selectAbove", &["Layers"]),
    ("layer.selectBelow", &["Layers"]),
    ("layer.selectTop", &["Layers"]),
    ("layer.selectBottom", &["Layers"]),
    ("layer.showOnly", &["Layers"]),
    ("layer.stampVisible", &["Layers"]),
    ("layer.stampDown", &["Layers"]),
    ("layer.toggleLockTransparency", &["Layers"]),
    ("layer.toggleMaskOverlay", &["Layers"]),
    ("layer.layerMask.clear", &["Layers"]),
    ("layer.artboard.addBeside", &["Artboards"]),
    ("layer.artboard.delete", &["Artboards"]),
    ("layer.smartObjects.updateChanged", &["Layer", "Smart Objects"]),
    // Timeline
    ("timeline.nextFrame", &["Timeline"]),
    ("timeline.previousFrame", &["Timeline"]),
    // View
    ("view.resetRulerOrigin", &["Rulers"]),
    ("view.colorSamplers.clear", &["Color Sampler"]),
    ("image.analysis.straightenLayer", &["Ruler"]),
];

/// Commands Search leaves out: an id, or every id that starts with a prefix ending in `.`, and why.
#[cfg(test)]
pub(crate) const LEFT_OUT: &[(&str, &str)] = &[
    // Whole families
    ("actions.", "the Actions panel's buttons and menu"),
    ("brush.", "the Brushes and Brush Settings panels"),
    ("channel.", "the Channels panel's rows (visibility, targets, options)"),
    ("cloneSource.", "the Clone Source panel's fields"),
    ("command.", "a query for agents"),
    ("count.", "the removed Count tool, kept so old files open"),
    ("document.", "queries for agents and New Document's presets"),
    ("filter.gallery.", "Filter Gallery's own list (Effects › Filter Gallery is in Search)"),
    ("filter.blur.", "types of the one Blur, each with a row (hr_search::type_rows)"),
    ("filter.blurGallery.", "types of the one Blur, each with a row (hr_search::type_rows)"),
    ("gradient.", "the Gradients panel and the Gradient tool's handles"),
    ("history.", "the History panel's rows"),
    ("jobs.", "the progress bar's Cancel"),
    ("layer.frame.", "the Frame tool and Properties"),
    ("layer.layerStyle.", "the effects' own settings"),
    ("layer.newAdjustmentLayer.", "the original's adjustment layers; the live effects replaced them"),
    ("layer.smartFilter.", "the Effects list's own edits"),
    ("layerComp.", "the Layer Comps panel's rows and options"),
    ("measurementLog.", "the removed Measurement Log, kept so old files open"),
    ("notes.", "the Note tool and the Notes panel"),
    ("paint.", "a stroke of a painting tool (the tools are in Search)"),
    ("path.", "an edit of the Pen and path tools, or a row of the Paths panel"),
    ("pattern.", "the Patterns panel"),
    ("plugin.", "Effects › Plug-ins"),
    ("prefs.", "Preferences' fields"),
    ("session.", "a query for agents"),
    ("shape.", "the shape tools, Properties and the Shapes panel"),
    ("slice.", "the removed Slice tool, kept so old files open"),
    ("style.presets.", "the Styles panel"),
    ("swatches.", "the Swatches panel"),
    ("timeline.", "the Timeline panel's fields"),
    ("tool.presets.", "the Tool Presets panel"),
    ("type.characterStyle.", "the Character Styles panel's rows"),
    ("type.paragraphStyle.", "the Paragraph Styles panel's rows"),
    ("type.font.", "the font list's star"),
    ("updates.", "the round update button"),
    ("variables.", "a query for agents"),
    ("view.colorSamplers.", "the Color Sampler tool"),
    // Single steps
    ("color.profileMismatch", "the question asked when a file opens"),
    ("edit.fillBackgroundPreserve", "the Shift variant of its key; Fill with Background Color is in Search"),
    ("edit.fillForegroundPreserve", "the Shift variant of its key; Fill with Foreground Color is in Search"),
    ("edit.fillHistory", "Edit › Fill, Contents: History"),
    ("edit.installedProfiles", "a query for agents"),
    ("edit.perspectiveWarp", "Edit › Perspective Warp when it is confirmed"),
    ("edit.profileInfo", "a query for agents"),
    ("edit.puppetWarp", "Edit › Puppet Warp when it is confirmed"),
    ("edit.transform", "Free Transform when it is confirmed"),
    ("edit.transform.warpGrid", "the Warp options"),
    ("file.approveMemory", "the question asked when a large file opens"),
    ("file.automate.runDroplet", "run by the system when files are dropped on a droplet"),
    ("file.export.presets.", "the export dialogs' presets"),
    ("file.export.quickExport", "File › Export › Quick Export runs it with its settings"),
    ("file.exrParts", "a query for agents"),
    ("file.print.", "the Print dialog"),
    ("file.printers", "a query for agents"),
    ("file.revealInFinder", "the document tab's menu"),
    ("filter.convertForSmartFilters", "every effect is live already"),
    ("filter.distort.ripple", "part of Wave, which Search finds as Ripple"),
    ("filter.noise.despeckle", "left out of the Effects menu"),
    ("filter.render.lensFlare", "the original's Lens Flare; ours is in Search"),
    ("filter.sharpen.sharpen", "left out of the Effects menu; Smart Sharpen and Unsharp Mask are in Search"),
    ("filter.sharpen.sharpenEdges", "left out of the Effects menu"),
    ("filter.sharpen.sharpenMore", "left out of the Effects menu"),
    ("image.adjustments.colorLookup.list", "a query for agents"),
    ("image.adjustments.desaturate", "Hue/Saturation, which Search finds as Desaturate"),
    ("image.analysis.countTool", "the removed Count tool, kept so old files open"),
    ("image.analysis.placeScaleMarker", "the removed measurement commands, kept so old files open"),
    ("image.analysis.recordMeasurements", "the removed measurement commands, kept so old files open"),
    ("image.analysis.rulerTool", "the Ruler tool, which Search lists as a tool"),
    ("image.analysis.selectDataPoints", "the removed measurement commands, kept so old files open"),
    ("image.analysis.setMeasurementScale", "the removed measurement commands, kept so old files open"),
    ("image.analysis.info", "a query for agents"),
    ("image.autoColor", "the Auto button of Levels and Curves, which Search finds as Auto Color"),
    ("image.autoContrast", "the Auto button of Levels and Curves, which Search finds as Auto Contrast"),
    ("image.autoTone", "the Auto button of Levels and Curves, which Search finds as Auto Tone"),
    ("image.detectFaces", "Liquify's faces"),
    ("image.perspectiveCrop", "the Perspective Crop tool"),
    ("layer.addAboveToSelection", "Shift+Alt+] in Layers"),
    ("layer.addBelowToSelection", "Shift+Alt+[ in Layers"),
    ("layer.artboard.set", "the Artboard tool and Properties"),
    ("layer.copyToDocument", "dragging layers to another document"),
    ("layer.fill.", "a fill layer's settings"),
    ("layer.layerMask.edit", "Properties while a mask is selected"),
    ("layer.layerMask.moveTo", "dragging a mask between layers"),
    ("layer.list", "a query for agents"),
    ("layer.moveTo", "dragging a layer"),
    ("layer.new.frame", "the Frame tool"),
    ("layer.newLayerBasedSlice", "the removed Slice tool, kept so old files open"),
    ("layer.pickAt", "clicking a layer on the canvas"),
    ("layer.releaseClippingMask", "Layer › Create Clipping Mask turns into it"),
    ("layer.select", "clicking a layer"),
    ("layer.selectInRect", "the Move tool's marquee"),
    ("layer.setAdjustment", "Properties"),
    ("layer.setEffectsExpanded", "the arrow on a layer's row"),
    ("layer.setEffectsVisible", "the eye on the effects row"),
    ("layer.setExpanded", "the arrow on a group's row"),
    ("layer.setLabelColor", "the colours in a layer's right-click menu"),
    ("layer.setProps", "Opacity, Fill and Blend Mode in Layers (found by those names)"),
    ("layer.showLayers", "Layer › Hide Layers turns into it"),
    ("layer.smartObjects.", "steps of the Smart Object menu and its documents"),
    ("layer.translate", "the Move tool"),
    ("layer.vectorMask.edit", "the path tools on a vector mask"),
    ("layer.vectorMask.fromPath", "Layer › Vector Mask › Current Path, the same; the Pen's bar runs it"),
    ("layer.vectorMask.info", "a query for agents"),
    ("layer.xmpMetadata", "a query for agents"),
    ("select.drop", "dropping a moved selection"),
    ("select.float", "dragging a selection's pixels"),
    ("select.lasso", "the Lasso tools"),
    ("select.magicWand", "the Magic Wand tool"),
    ("select.magneticLasso", "the Magnetic Lasso tool"),
    ("select.object", "the Object Selection tool"),
    ("select.quick", "the Quick Selection tool"),
    ("select.rect", "the Marquee tools"),
    ("select.refineEdge", "Select and Mask when it is confirmed"),
    ("tools.rotateBrush", "the arrow keys with a brush"),
    ("tools.setBrush", "the brush picker"),
    ("tools.setColors", "the Color Picker (in Search as Color Picker)"),
    ("type.caret", "typing in a text"),
    ("type.edit", "typing in a text"),
    ("type.fillPath", "clicking inside a shape with the Type tool"),
    ("type.fonts", "a query for agents"),
    ("type.hitTest", "a query for agents"),
    ("type.info", "a query for agents"),
    ("type.insertText", "the Glyphs panel"),
    ("type.navigate", "the arrow keys in a text"),
    ("type.setPathPlacement", "dragging a text along its path"),
    ("type.setStyle", "the Character panel's fields (found by their names)"),
    ("view.deleteGuide", "dragging a guide away"),
    ("view.editGuide", "a guide's own menu"),
    ("view.clearSlices", "the removed Slice tool, kept so old files open"),
    ("view.lockSlices", "the removed Slice tool, kept so old files open"),
    ("view.layerMask", "Alt-clicking a mask"),
    ("view.moveGuide", "dragging a guide"),
    ("view.proofSetup", "View › Proof Setup's rows run it"),
    ("view.setRulerOrigin", "dragging from the rulers' corner"),
];

/// The place shown for a listed command `id`.
pub(super) fn place(id: &str) -> Option<&'static [&'static str]> {
    LISTED.iter().find(|(i, _)| *i == id).map(|(_, p)| *p)
}

/// Every listed command without a menu place (`in_menus`), in this file's order.
pub(super) fn listed(in_menus: &std::collections::HashSet<String>) -> impl Iterator<Item = &'static str> {
    LISTED.iter().map(|(id, _)| *id).filter(|id| !in_menus.contains(*id))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn left_out(id: &str) -> bool {
        LEFT_OUT.iter().any(|(i, _)| *i == id || (i.ends_with('.') && id.starts_with(i)))
    }

    /// A feature must never be missing from Search by accident (Magnus's standing rule).
    #[test]
    fn every_command_without_a_menu_is_listed_or_left_out_on_purpose() {
        let fork = photocraft_engine::cmd::hr_registry::ids();
        let missing: Vec<&str> = photocraft_engine::command_specs()
            .into_iter()
            .filter(|c| c.menu.is_empty() && !fork.contains(&c.id))
            .map(|c| c.id)
            .filter(|id| !crate::menu_catalog::CATALOG.iter().any(|r| r.3 == *id))
            .filter(|id| place(id).is_none() && !left_out(id))
            .collect();
        assert!(missing.is_empty(), "add these to LISTED, or to LEFT_OUT with the reason: {missing:#?}");
    }

    #[test]
    fn the_tables_name_real_commands() {
        for (id, path) in LISTED {
            assert!(photocraft_engine::commands::find(id).is_some(), "{id}");
            assert!(!path.is_empty(), "{id}");
        }
        let all: Vec<&str> = photocraft_engine::command_specs().into_iter().map(|c| c.id).collect();
        for (id, why) in LEFT_OUT {
            assert!(!why.is_empty());
            assert!(all.iter().any(|c| c == id || (id.ends_with('.') && c.starts_with(id))), "{id} matches nothing: remove the row");
        }
    }
}
