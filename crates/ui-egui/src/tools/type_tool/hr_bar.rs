//! fork(menus-prompts): the type controls of the contextual task bar (UPSTREAM.md › Contextual task bar): font,
//! style, size, colour and alignment of the selected type, the same controls (and the same
//! edits) as the Type options bar, without its orientation, anti-aliasing, direction and commit
//! buttons.

use super::super::defaults::{apply, open_color_picker, shown_scale, type_unit};
use super::super::fonts::{font_picker, font_picker_tip, fonts_ready, selected_style, style_label, styles};
use super::super::panel::MetricChoice;
use super::super::{Color32, PhotocraftApp, Stroke, json};
use super::{shown_family, size_field, styles_at};

/// Font, style, size, colour and alignment, for the type the Type controls target.
pub fn compact_bar(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    let t = crate::theme::Tokens::get(ui.ctx());
    let shown = styles_at(app).map(|(c, p)| (shown_family(app, &c), selected_style(&c), c.size_pt * shown_scale(app), c.color, p.align));
    let o = app.ui.tool_options.clone();
    let (mut fam, mut style, size) = match &shown {
        Some((f, s, z, _, _)) => (f.clone(), if s.is_empty() { "Regular".into() } else { s.clone() }, *z),
        None => (o.type_font.clone(), o.type_style.clone(), o.type_size),
    };
    if fonts_ready(ui, 150.0 + ui.spacing().item_spacing.x + 100.0) {
        if let Some(picked) = font_picker(app, ui, &mut fam, 150.0) {
            app.ui.tool_options.type_font = fam.clone();
            let st = styles(&fam);
            let picked = picked.filter(|s| st.contains(s));
            style = match &picked {
                Some(s) => s.clone(),
                None if st.contains(&style) => style,
                None => st.first().cloned().unwrap_or_else(|| "Regular".into()),
            };
            app.ui.tool_options.type_style = style.clone();
            match picked {
                Some(s) => apply(app, ui.ctx(), json!({"font": fam, "fontStyle": s})),
                None => apply(app, ui.ctx(), json!({"font": fam})),
            }
        }
        font_picker_tip(ui, tl!("Search and select fonts"));
        let style_family = if fam.is_empty() { styles_at(app).map(|(c, _)| c.font_family).unwrap_or_default() } else { fam.clone() };
        let opts: Vec<(String, String)> = styles(&style_family).into_iter().map(|s| (s.clone(), style_label(&s))).collect();
        let opts_ref: Vec<(String, &str)> = opts.iter().map(|(a, b)| (a.clone(), b.as_str())).collect();
        if crate::widgets::dropdown(ui, "hr-bar-type-style", tl!("Style"), &mut style, &opts_ref, 100.0) {
            app.ui.tool_options.type_style = style.clone();
            apply(app, ui.ctx(), json!({"fontStyle": style}));
        }
    }
    let (unit, label) = type_unit(app);
    let mut display = size * unit;
    let edited = ui.push_id("hr-bar-size", |ui| size_field(ui, &mut display, unit, label)).inner;
    if let Some(size) = match edited {
        Some(MetricChoice::Typed(v)) => Some(v / unit),
        Some(MetricChoice::Preset(pt)) => Some(pt),
        _ => None,
    } {
        app.ui.tool_options.type_size = size;
        apply(app, ui.ctx(), json!({"size": size, "metricsAsShown": true}));
    }
    // Text colour swatch with the colour picker.
    let c = shown
        .as_ref()
        .map(|s| {
            let v = s.3.to_rgb();
            [v[0], v[1], v[2], 1.0]
        })
        .unwrap_or(app.session.tools.foreground);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(24.0, 18.0), egui::Sense::click());
    let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    ui.painter().rect_filled(rect, 2.0, Color32::from_rgb(q(c[0]), q(c[1]), q(c[2])));
    ui.painter().rect_stroke(rect, 2.0, Stroke::new(1.0, t.field_border), egui::StrokeKind::Outside);
    let resp = resp.on_hover_text(tl!("Set text color"));
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tl!("Set the text color")));
    if resp.clicked() {
        open_color_picker(app, [c[0], c[1], c[2]]);
    }
    let shown_align = match shown.as_ref().map(|s| s.4) {
        Some(photocraft_doc::text::TextAlign::Left) => "left",
        Some(photocraft_doc::text::TextAlign::Center) => "center",
        Some(photocraft_doc::text::TextAlign::Right) => "right",
        Some(_) => "",
        None => o.type_align.as_str(),
    };
    let item = ui.spacing().item_spacing.x;
    ui.spacing_mut().item_spacing.x = 0.0;
    for (align, icon, tip) in
        [("left", "align-left", tl!("Left align text")), ("center", "align-center", tl!("Center text")), ("right", "align-right", tl!("Right align text"))]
    {
        if crate::icons::button(ui, icon, 26.0, shown_align == align, tip).clicked() {
            app.ui.tool_options.type_align = align.into();
            apply(app, ui.ctx(), json!({"align": align}));
        }
    }
    ui.spacing_mut().item_spacing.x = item;
}
