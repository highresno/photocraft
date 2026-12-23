//! fork(vector-panels): the stroke width Profile menu (UPSTREAM.md › Width tool), one menu for the Stroke
//! panel and the Width tool's options: the built-in profiles, Magnus's own saved ones, and Save.
//! It sets the profile of every selected stroked shape through `shape.edit`, one History step.
//! Saved profiles are kept with the tool options (`ToolOptions::hr_width_profiles`).

use egui::{Color32, Sense, Ui, vec2};
use photocraft_doc::hr_width::{PRESETS, WidthProfile};
use photocraft_doc::{LayerId, ShapeStroke};
use serde_json::json;

use crate::PhotocraftApp;
use crate::theme::Tokens;

const ROW: f32 = 26.0;
const THUMB: egui::Vec2 = vec2(64.0, 14.0);

/// A saved profile.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct SavedProfile {
    pub name: String,
    pub profile: WidthProfile,
}

/// The selected shapes with a stroke.
fn stroked(app: &PhotocraftApp) -> Vec<(LayerId, ShapeStroke)> {
    crate::hr_shape_paint::targets(app).into_iter().filter_map(|(id, _, s)| Some((id, s.filter(|s| s.width > 0.0)?))).collect()
}

/// The profile of a stroke (its first subpath's when they differ).
fn profile_of(s: &ShapeStroke) -> WidthProfile {
    s.width_profile(0).cloned().unwrap_or_default()
}

fn alike(a: &WidthProfile, b: &WidthProfile) -> bool {
    let (a, b) = (a.clone().closed(), b.clone().closed());
    if a.is_uniform() || b.is_uniform() {
        return a.is_uniform() && b.is_uniform();
    }
    a.points.len() == b.points.len()
        && a.points.iter().zip(&b.points).all(|(p, q)| (p.t - q.t).abs() < 1e-4 && (p.left - q.left).abs() < 1e-3 && (p.right - q.right).abs() < 1e-3)
}

/// The name of the selected strokes' profile; "—" when they differ.
fn current_name(saved: &[SavedProfile], shapes: &[(LayerId, ShapeStroke)]) -> String {
    let Some((_, first)) = shapes.first() else { return tl!("Uniform").to_string() };
    let p = profile_of(first);
    if shapes.iter().any(|(_, s)| !alike(&profile_of(s), &p)) {
        return "—".into();
    }
    let preset = PRESETS.iter().find(|(id, _)| WidthProfile::preset(id).is_some_and(|q| alike(&q, &p)));
    preset
        .map(|(_, name)| tl!(name).to_string())
        .or_else(|| saved.iter().find(|s| alike(&s.profile, &p)).map(|s| s.name.clone()))
        .unwrap_or_else(|| tl!("Custom").to_string())
}

/// The profile drawn as a small stroke.
fn thumb(ui: &Ui, rect: egui::Rect, p: &WidthProfile, color: Color32) {
    let curve = p.curve(false);
    let k = rect.height() / 2.0 / p.widest().max(1.0) as f32;
    let n = 32;
    let at = |i: i32| {
        let (l, r) = curve.at(f64::from(i) / f64::from(n));
        let x = egui::lerp(rect.x_range(), i as f32 / n as f32);
        (egui::pos2(x, rect.center().y - (l as f32 * k).max(0.4)), egui::pos2(x, rect.center().y + (r as f32 * k).max(0.4)))
    };
    for i in 0..n {
        let ((a, b), (c, d)) = (at(i), at(i + 1));
        ui.painter().add(egui::Shape::convex_polygon(vec![a, c, d, b], color, egui::Stroke::NONE));
    }
}

/// One row: the drawn profile and its name. `delete` adds a delete button. Returns
/// (picked, delete clicked).
fn row(ui: &mut Ui, name: &str, p: &WidthProfile, on: bool, delete: bool) -> (bool, bool) {
    let t = Tokens::get(ui.ctx());
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width().max(190.0), ROW), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::MenuItemRadio, true, on, name));
    if resp.hovered() || resp.has_focus() || on {
        ui.painter().rect_filled(rect, t.radius_sm, if on { t.accent.gamma_multiply(0.35) } else { t.hover });
    }
    thumb(ui, egui::Rect::from_center_size(egui::pos2(rect.left() + 8.0 + THUMB.x / 2.0, rect.center().y), THUMB), p, t.text);
    let left = egui::pos2(rect.left() + THUMB.x + 20.0, rect.center().y);
    ui.painter().text(left, egui::Align2::LEFT_CENTER, name, egui::TextStyle::Body.resolve(ui.style()), t.text);
    let mut gone = false;
    if delete {
        let b = egui::Rect::from_center_size(egui::pos2(rect.right() - ROW / 2.0, rect.center().y), vec2(20.0, 20.0));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(b).id_salt(("hr-width-profile-delete", name)));
        gone = crate::icons::button_with_icon_size(&mut child, "x", 20.0, 12.0, false, tl!("Delete Profile")).clicked();
    }
    (resp.clicked() && !gone, gone)
}

enum Act {
    Set(WidthProfile),
    Delete(usize),
    Save(String),
}

/// The Profile menu, `width` wide; off while no stroked shape is selected.
pub(crate) fn menu(app: &mut PhotocraftApp, ui: &mut Ui, id: &str, width: f32) {
    let shapes = stroked(app);
    let saved = app.ui.tool_options.hr_width_profiles.clone();
    let now = shapes.first().map(|(_, s)| profile_of(s)).unwrap_or_default();
    let name = current_name(&saved, &shapes);
    let mut act: Option<Act> = None;
    let draft_id = egui::Id::unique((id, "draft"));
    ui.add_enabled_ui(!shapes.is_empty(), |ui| {
        crate::widgets::combo_list(ui, id, name.clone(), width, egui::PopupCloseBehavior::CloseOnClickOutside, |ui| {
            ui.set_min_width(200.0);
            for (id, label) in PRESETS {
                let p = WidthProfile::preset(id).unwrap_or_default();
                if row(ui, tl!(label), &p, name == tl!(label), false).0 {
                    act = Some(Act::Set(p));
                    ui.close();
                }
            }
            if !saved.is_empty() {
                ui.separator();
            }
            for (i, s) in saved.iter().enumerate() {
                let (picked, gone) = row(ui, &s.name, &s.profile, name == s.name, true);
                if picked {
                    act = Some(Act::Set(s.profile.clone()));
                    ui.close();
                }
                if gone {
                    act = Some(Act::Delete(i));
                }
            }
            if now.is_uniform() || saved.iter().any(|s| alike(&s.profile, &now)) {
                return;
            }
            ui.separator();
            ui.horizontal(|ui| {
                let mut draft = ui.data(|d| d.get_temp::<String>(draft_id)).unwrap_or_else(|| format!("{} {}", tl!("Profile"), saved.len() + 1));
                let r = ui.add(egui::TextEdit::singleline(&mut draft).desired_width(118.0));
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                let save = crate::widgets::secondary_button(ui, tl!("Save"), 0.0).clicked() || enter;
                if save && !draft.trim().is_empty() {
                    act = Some(Act::Save(draft.trim().chars().take(60).collect()));
                    ui.data_mut(|d| d.remove::<String>(draft_id));
                    ui.close();
                } else {
                    ui.data_mut(|d| d.insert_temp(draft_id, draft));
                }
            });
        });
    });
    match act {
        Some(Act::Set(p)) => set(app, &shapes, &p),
        Some(Act::Delete(i)) if i < saved.len() => {
            app.ui.tool_options.hr_width_profiles.remove(i);
        }
        Some(Act::Save(name)) => {
            let mut profile = now;
            // A saved profile fits any path: its helper points become ordinary ones.
            profile.points.iter_mut().for_each(|p| p.auto = false);
            app.ui.tool_options.hr_width_profiles.push(SavedProfile { name, profile });
        }
        _ => {}
    }
}

fn set(app: &mut PhotocraftApp, shapes: &[(LayerId, ShapeStroke)], p: &WidthProfile) {
    let key = format!("hr-width-profile-{}", app.ui.alloc_id());
    let widths = json!([p.points]);
    if let Err(e) = crate::hr_shape_paint::edit_each(app, shapes, &key, |(id, _)| Some((*id, json!({"stroke": {"widths": widths.clone()}})))) {
        app.ui.status = e;
        app.ui.status_error = true;
    }
}
