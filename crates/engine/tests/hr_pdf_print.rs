//! fork(guides-fields-text): the files PDF Options makes for print (UPSTREAM.md › PDF Options). Its
//! own binary, since the artboard model is a process-wide switch.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use photocraft_cms::{Builtin, Profile};
use photocraft_doc::Document;
use photocraft_engine::Session;
use photocraft_engine::artboard_cmds::hr_model;
use serde_json::{Value, json};

/// A press's profile: the app's own with another maker and version, which no built-in has.
fn press(dir: &std::path::Path, version: u8) -> String {
    let mut icc = Builtin::CoatedCmyk.profile().to_bytes().to_vec();
    icc[8] = version;
    icc[80..84].copy_from_slice(b"TEST");
    Profile::parse(&icc).unwrap();
    let path = dir.join(format!("press-v{version}.icc"));
    std::fs::write(&path, icc).unwrap();
    path.to_string_lossy().into_owned()
}

/// Two artboards of 60 x 40 mm at 150 DPI, 10 mm apart: solid, gradient and see-through shapes, a
/// shadow and pixels on the first; one shape on the second.
fn session() -> Session {
    hr_model::set_enabled(true);
    let mut s = Session::new();
    s.execute("file.new", json!({"width": 354, "height": 236, "resolution": 150})).unwrap();
    s.execute("layer.new.layer", json!({})).unwrap();
    s.execute("edit.fill", json!({"contents": "color", "color": "#2060a0"})).unwrap();
    s.execute("shape.create", json!({"rect": [20, 20, 100, 60], "fill": "#ff8000"})).unwrap();
    s.execute("shape.create", json!({"rect": [60, 50, 100, 60], "fill": "#00c040"})).unwrap();
    s.execute("layer.setProps", json!({"opacity": 0.5})).unwrap();
    s.execute("shape.create", json!({"rect": [200, 40, 80, 80], "fill": "#ffffff"})).unwrap();
    s.execute("layer.layerStyle.dropShadow", json!({"distance": 12, "size": 8})).unwrap();
    s.execute("shape.create", json!({"rect": [40, 160, 60, 40], "fill": "#d02020"})).unwrap();
    let first = s.active().unwrap().active_layer.unwrap();
    s.execute("layer.new.artboard", json!({"rect": [413, 0, 354, 236]})).unwrap();
    s.execute("shape.create", json!({"rect": [430, 20, 200, 100], "fill": "#4040ff"})).unwrap();
    s.execute("layer.select", json!({"layer": first.0})).unwrap();
    s
}

fn save(s: &mut Session, path: &std::path::Path, options: Value) -> Result<(String, Vec<u8>), String> {
    let mut p = json!({"path": path.to_str().unwrap(), "overwrite": true});
    p.as_object_mut().unwrap().extend(options.as_object().unwrap().clone());
    s.execute("file.saveACopy", p).map_err(|e| e.to_string())?;
    let bytes = std::fs::read(path).unwrap();
    Ok((String::from_utf8_lossy(&bytes).into_owned(), bytes))
}

fn read_back(bytes: &[u8]) -> Document {
    photocraft_io::import_with_options("a.pdf", bytes, &photocraft_io::ImportOptions { pdf_dpi: 150.0, ..Default::default() }).unwrap().document
}

fn scratch(name: &str) -> std::path::PathBuf {
    // With a folder given the files are kept, for a check with other programs.
    let dir = std::env::var_os("HR_PDF_OUT")
        .map_or_else(|| std::env::temp_dir().join(format!("hr-pdf-{name}-{}", std::process::id())), |d| std::path::PathBuf::from(d).join(name));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn clean(dir: &std::path::Path) {
    if std::env::var_os("HR_PDF_OUT").is_none() {
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[test]
fn a_print_file_says_what_it_is_and_holds_only_what_it_may() {
    let dir = scratch("print");
    let mut s = session();
    let icc = press(&dir, 2);
    let (x4, bytes) = save(&mut s, &dir.join("x4.pdf"), json!({"pdfStandard": "x4", "pdfProfile": icc, "pdfBleedMm": 3})).unwrap();
    assert!(x4.starts_with("%PDF-1.6") && x4.contains("/S /GTS_PDFX") && x4.contains("PDF/X-4</pdfxid"));
    assert!(x4.contains("/TrimBox") && x4.contains("/SMask") && x4.contains("/ID [<"));
    for not in ["/DeviceRGB", "/ICCBased", "/Helvetica"] {
        assert!(!x4.contains(not), "{not}");
    }
    // It looks as before, as far as the inks go.
    let px = photocraft_compose::flatten(&read_back(&bytes));
    let w = read_back(&bytes).size.width as usize;
    let orange = px.px[30 * w + 30];
    assert!(orange[0] > 0.7 && orange[1] > 0.3 && orange[2] < 0.35, "{orange:?}");

    let (x1a, _) = save(&mut s, &dir.join("x1a.pdf"), json!({"pdfStandard": "x1a", "pdfProfile": icc, "pdfJpeg": 12})).unwrap();
    assert!(x1a.starts_with("%PDF-1.3") && x1a.contains("(PDF/X-1a:2001)") && x1a.contains("/TrimBox [0 0") && x1a.contains("/DCTDecode"));
    for not in ["/DeviceRGB", "/ICCBased", "/SMask", "/ca ", "/Group", "/Metadata"] {
        assert!(!x1a.contains(not), "{not}");
    }

    // Never a label the file can't live up to.
    let v4 = press(&dir, 4);
    for bad in [
        json!({"pdfStandard": "x4"}),
        json!({"pdfStandard": "x4", "pdfProfile": "srgb"}),
        json!({"pdfStandard": "x4", "pdfProfile": "coated-cmyk"}),
        json!({"pdfStandard": "x1a", "pdfProfile": v4}),
        json!({"pdfStandard": "x5", "pdfProfile": icc}),
        json!({"pdfBleedMm": 20}),
        json!({"pdfJpeg": 13}),
        json!({"pdfArtboards": "some"}),
    ] {
        assert!(save(&mut s, &dir.join("no.pdf"), bad.clone()).is_err(), "{bad}");
    }
    assert!(!dir.join("no.pdf").exists());
    assert!(s.active().unwrap().doc.icc_profile.is_none(), "the document keeps its colours");
    clean(&dir);
}

#[test]
fn the_artboards_go_in_as_pages_or_as_one_page() {
    let dir = scratch("boards");
    let mut s = session();
    let icc = press(&dir, 2);
    let pages = |t: &str| t.matches("/Type /Page ").count();
    let (one, _) = save(&mut s, &dir.join("active.pdf"), json!({"pdfJpeg": 6, "pdfProfile": "srgb"})).unwrap();
    assert_eq!(pages(&one), 1);
    let (all, _) = save(&mut s, &dir.join("all.pdf"), json!({"pdfArtboards": "all"})).unwrap();
    assert_eq!(pages(&all), 2);
    let (whole, bytes) = save(&mut s, &dir.join("whole.pdf"), json!({"pdfArtboards": "whole"})).unwrap();
    assert_eq!(pages(&whole), 1);
    let back = read_back(&bytes);
    assert_eq!((back.size.width, back.size.height), (767, 236));
    let px = photocraft_compose::flatten(&back);
    let at = |x: usize, y: usize| px.px[y * 767 + x];
    // The first board, the gap between them (paper), and the second board's shape.
    assert!((at(5, 5)[2] - 0.627).abs() < 0.04, "{:?}", at(5, 5));
    assert!(at(383, 100)[..3].iter().all(|v| *v > 0.98), "{:?}", at(383, 100));
    assert!(at(500, 60)[2] > 0.95 && at(500, 60)[0] < 0.3, "{:?}", at(500, 60));
    for standard in ["x1a", "x4"] {
        let (text, _) = save(
            &mut s,
            &dir.join(format!("whole-{standard}.pdf")),
            json!({"pdfArtboards": "whole", "pdfStandard": standard, "pdfProfile": icc, "pdfScale": 2, "pdfPpi": 100}),
        )
        .unwrap();
        assert_eq!((pages(&text), text.contains("/SMask")), (1, standard == "x4"));
    }
    let r = s.execute("file.export.artboardsToPdf", json!({"path": dir.join("export.pdf").to_str().unwrap(), "pdfPpi": 72})).unwrap();
    assert_eq!(r["pages"], 2);
    clean(&dir);
}
