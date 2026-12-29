//! fork(guides-fields-text): the choices of PDF Options and their presets (UPSTREAM.md › PDF Options),
//! apart from the window that shows them (`hr_pdf_options_ui`).
//!
//! A preset fills the settings it is about; the ones for print say nothing about scale and PPI, so
//! picking one never changes the size of a print. A setting changed by hand turns the preset to
//! Custom. Saved presets hold every setting.

use photocraft_doc::Document;
use photocraft_engine::file_cmds::{pdf_page_param, pdf_profile, record_pdf_page};
use photocraft_engine::installed_profiles::InstalledProfile;
use photocraft_io::pdf::hr_ink::PdfProfile;
use photocraft_io::pdf::hr_output::{Boards, PdfPage};
use photocraft_io::pdf::hr_standard::{Standard, is_press};
use serde_json::{Value, json};

use crate::PhotocraftApp;

/// Where the saved presets and the last answer are kept (`prefs.dialogs`).
const PRESETS_KEY: &str = "hrPdfPresets";
const LAST_KEY: &str = "hrPdfOptions";
/// The most profile files remembered from Choose Profile….
const MAX_FILES: usize = 12;

const PROOF_PPI: f32 = 150.0;
const PROOF_JPEG: u8 = 9;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Preset {
    PrintX4,
    PrintX1a,
    Proof,
    Custom,
    Saved(String),
}

impl Preset {
    fn id(&self) -> String {
        match self {
            Preset::PrintX4 => "x4".into(),
            Preset::PrintX1a => "x1a".into(),
            Preset::Proof => "proof".into(),
            Preset::Custom => "custom".into(),
            Preset::Saved(name) => format!("saved:{name}"),
        }
    }

    fn parse(id: &str) -> Self {
        match id {
            "x4" => Preset::PrintX4,
            "x1a" => Preset::PrintX1a,
            "proof" => Preset::Proof,
            _ => id.strip_prefix("saved:").map_or(Preset::Custom, |n| Preset::Saved(n.into())),
        }
    }
}

/// A preset he saved: its name and the settings, written as a recorded save step has them.
#[derive(Clone, Debug, PartialEq)]
pub struct SavedPreset {
    pub name: String,
    page: PdfPage,
}

/// What the window shows.
#[derive(Clone, Debug, PartialEq)]
pub struct Form {
    /// One of the listed scales, or `None` for `custom`.
    pub scale: Option<u32>,
    pub custom: f32,
    pub ppi: f32,
    pub bleed: bool,
    /// Typed, in millimetres of the document; `None` follows the bleed guides.
    pub bleed_mm: Option<f64>,
    pub boards: Boards,
    pub profile: Option<PdfProfile>,
    pub jpeg: Option<u8>,
    pub standard: Option<Standard>,
}

impl Form {
    pub const SCALES: [u32; 5] = [1, 2, 5, 10, 20];

    fn of(page: &PdfPage, doc_ppi: f32) -> Self {
        let scale = Self::SCALES.into_iter().find(|n| f64::from(*n) == page.scale);
        Self {
            scale,
            custom: page.scale as f32,
            ppi: page.ppi.map_or(doc_ppi, |p| p as f32),
            bleed: page.bleed,
            bleed_mm: page.bleed_mm,
            boards: page.boards,
            profile: page.profile.clone(),
            jpeg: page.jpeg,
            standard: page.standard,
        }
    }

    pub fn page(&self) -> PdfPage {
        PdfPage {
            scale: self.scale.map_or(f64::from(self.custom), f64::from),
            ppi: Some(f64::from(self.ppi)),
            bleed: self.bleed,
            bleed_mm: self.bleed_mm,
            boards: self.boards,
            profile: self.profile.clone(),
            jpeg: self.jpeg,
            standard: self.standard,
        }
    }
}

/// The form with its preset, and what can be picked in it.
#[derive(Clone, Debug)]
pub struct Choices {
    pub form: Form,
    pub preset: Preset,
    pub saved: Vec<SavedPreset>,
    /// Profiles on the PC, as they were when the window opened.
    pub installed: Vec<InstalledProfile>,
    /// Profiles picked as files, newest first.
    pub files: Vec<PdfProfile>,
    /// The press used last, for the presets that need one.
    press: Option<PdfProfile>,
    srgb: Option<PdfProfile>,
}

fn is_press_profile(p: &PdfProfile) -> bool {
    photocraft_cms::Profile::parse(&p.icc).is_ok_and(|p| is_press(&p))
}

/// Whether an installed profile can be the press of a PDF/X file.
pub fn installed_press(i: &InstalledProfile) -> bool {
    i.class == photocraft_cms::ProfileClass::Output && i.color_space == photocraft_cms::ColorSpace::Cmyk
}

/// The coated paper most European print shops ask for, when it is on the PC.
fn usual_press(installed: &[InstalledProfile]) -> Option<PdfProfile> {
    ["coated fogra39", "iso coated v2", "pso coated v3", "coated fogra51"]
        .iter()
        .find_map(|name| installed.iter().find(|i| installed_press(i) && i.description.to_lowercase().starts_with(name)))
        .and_then(|i| pdf_profile(&i.path).ok())
}

impl Choices {
    /// The choices a save of `doc` starts from: the last answer's preset and colours, with the
    /// document's own size, unless a saved preset gives one.
    pub fn open(app: &PhotocraftApp, doc: &Document) -> Self {
        let prefs = &app.session.prefs().dialogs;
        let page_of = |v: &Value| pdf_page_param(v, "file.saveAs").ok().flatten();
        let saved: Vec<SavedPreset> = prefs
            .get(PRESETS_KEY)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|v| Some(SavedPreset { name: v.get("name")?.as_str()?.to_string(), page: page_of(v.get("settings")?)? }))
            .collect();
        let last = prefs.get(LAST_KEY);
        let text = |k: &str| last.and_then(|l| l.get(k)).and_then(Value::as_str);
        let files = last
            .and_then(|l| l.get("files"))
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|f| pdf_profile(f.as_str()?).ok())
            .take(MAX_FILES)
            .collect();
        let installed = photocraft_engine::installed_profiles::installed();
        let press = text("press").and_then(|s| pdf_profile(s).ok()).filter(is_press_profile).or_else(|| usual_press(&installed));
        let doc_ppi = doc.resolution_dpi.max(1.0);
        let start = last.and_then(|l| page_of(l.get("settings")?));
        let own = PdfPage { scale: 1.0, ppi: None, bleed: true, bleed_mm: None, boards: Boards::Active, ..start.unwrap_or_default() };
        let mut out = Self {
            form: Form::of(&own, doc_ppi),
            preset: Preset::Custom,
            saved,
            installed,
            files,
            press,
            srgb: pdf_profile(photocraft_cms::Builtin::Srgb.id()).ok(),
        };
        let first = if out.press.is_some() { Preset::PrintX4 } else { Preset::Custom };
        out.pick(text("preset").map_or(first, Preset::parse));
        out
    }

    /// The form as `preset` fills it; `None` for Custom, and for a saved one that is gone.
    fn filled(&self, preset: &Preset) -> Option<Form> {
        let mut f = self.form.clone();
        match preset {
            Preset::PrintX4 | Preset::PrintX1a => {
                f.standard = Some(if *preset == Preset::PrintX4 { Standard::X4 } else { Standard::X1a });
                f.jpeg = None;
                f.bleed = true;
                f.profile = f.profile.filter(is_press_profile).or_else(|| self.press.clone());
            }
            Preset::Proof => {
                f.standard = None;
                f.jpeg = Some(PROOF_JPEG);
                f.profile = self.srgb.clone();
                // A proof is never larger than what it shows.
                f.ppi = f.ppi.min(PROOF_PPI);
            }
            Preset::Custom => return None,
            Preset::Saved(name) => f = Form::of(&self.saved.iter().find(|s| s.name == *name)?.page, f.ppi),
        }
        Some(f)
    }

    pub fn pick(&mut self, preset: Preset) {
        match self.filled(&preset) {
            Some(f) => (self.form, self.preset) = (f, preset),
            None => self.preset = Preset::Custom,
        }
    }

    /// After a change by hand: Custom, unless the form still is what its preset gives.
    pub fn settle(&mut self) {
        if self.form.standard.is_some() {
            // A press picked for one print file is the one for the next.
            if let Some(p) = self.form.profile.as_ref().filter(|p| is_press_profile(p)) {
                self.press = Some(p.clone());
            }
        }
        if self.filled(&self.preset).as_ref() != Some(&self.form) {
            self.preset = Preset::Custom;
        }
    }

    /// Picks the kind of file; PDF/X takes only a press's profile.
    pub fn set_standard(&mut self, standard: Option<Standard>) {
        self.form.standard = standard;
        if standard.is_some() && !self.form.profile.as_ref().is_some_and(is_press_profile) {
            self.form.profile = self.press.clone();
        }
        self.settle();
    }

    /// Picks a profile chosen as a file.
    pub fn add_file(&mut self, profile: PdfProfile) {
        self.files.retain(|f| f.spec != profile.spec);
        self.files.insert(0, profile.clone());
        self.files.truncate(MAX_FILES);
        self.form.profile = Some(profile);
        self.settle();
    }

    pub fn save_preset(&mut self, app: &mut PhotocraftApp, name: &str) {
        let name: String = name.trim().chars().take(60).collect();
        if name.is_empty() {
            return;
        }
        self.saved.retain(|s| s.name != name);
        self.saved.push(SavedPreset { name: name.clone(), page: self.form.page() });
        self.preset = Preset::Saved(name);
        self.store(app);
    }

    pub fn delete_preset(&mut self, app: &mut PhotocraftApp, name: &str) {
        self.saved.retain(|s| s.name != name);
        self.preset = Preset::Custom;
        self.store(app);
    }

    fn store(&self, app: &mut PhotocraftApp) {
        let list: Vec<Value> = self.saved.iter().map(|s| json!({"name": s.name, "settings": settings(&s.page)})).collect();
        app.session.prefs.edit(|p| {
            p.dialogs.insert(PRESETS_KEY.into(), Value::Array(list));
        });
    }

    /// Keeps the answer for the next save.
    pub fn remember(&self, app: &mut PhotocraftApp) {
        let last = json!({
            "preset": self.preset.id(),
            "settings": settings(&self.form.page()),
            "press": self.press.as_ref().map(|p| p.spec.as_str()),
            "files": self.files.iter().map(|f| f.spec.as_str()).collect::<Vec<_>>(),
        });
        app.session.prefs.edit(|p| {
            p.dialogs.insert(LAST_KEY.into(), last);
        });
    }
}

fn settings(page: &PdfPage) -> Value {
    let mut step = json!({});
    record_pdf_page(page, &mut step);
    step
}

#[cfg(test)]
mod tests {
    use super::*;

    fn choices() -> Choices {
        let press = pdf_profile("coated-cmyk").ok();
        let form = Form::of(&PdfPage { scale: 10.0, ppi: Some(100.0), ..Default::default() }, 72.0);
        Choices { form, preset: Preset::Custom, saved: Vec::new(), installed: Vec::new(), files: Vec::new(), press, srgb: pdf_profile("srgb").ok() }
    }

    /// A print preset keeps the size of the print; a change by hand is Custom; a saved preset
    /// brings its size back.
    #[test]
    fn presets_fill_what_they_are_about() {
        let mut c = choices();
        c.pick(Preset::PrintX4);
        assert_eq!((c.form.scale, c.form.ppi, c.form.standard), (Some(10), 100.0, Some(Standard::X4)));
        c.form.ppi = 120.0;
        c.settle();
        assert_eq!(c.preset, Preset::PrintX4, "the size is not part of it");
        c.form.jpeg = Some(12);
        c.settle();
        assert_eq!(c.preset, Preset::Custom);
        c.saved.push(SavedPreset { name: "Shop".into(), page: c.form.page() });
        c.pick(Preset::Proof);
        assert_eq!((c.form.ppi, c.form.standard), (120.0, None), "a proof lowers the PPI, never raises it");
        c.pick(Preset::Saved("Shop".into()));
        assert_eq!((c.form.ppi, c.form.jpeg, c.form.standard), (120.0, Some(12), Some(Standard::X4)));
        c.settle();
        assert_eq!(c.preset, Preset::Saved("Shop".into()));
    }

    #[test]
    fn the_apps_own_cmyk_is_no_press() {
        assert!(!choices().press.as_ref().is_some_and(is_press_profile));
    }
}
