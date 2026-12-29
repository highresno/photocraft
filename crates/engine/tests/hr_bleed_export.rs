//! fork(guides-fields-text): guides in PSD and the trim line in PDF (UPSTREAM.md › Guides and bleed
//! in PSD and PDF). Its own binary, since the artboard model is a process-wide switch.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use photocraft_doc::hr_bleed::{Trim, trim};
use photocraft_doc::{Document, LayerId};
use photocraft_engine::Session;
use photocraft_engine::artboard_cmds::hr_model;
use photocraft_io::{ExportOptions, export, import};
use serde_json::json;

/// 60 x 90 mm at 300 DPI, twice, side by side.
fn two_boards() -> (Session, LayerId, LayerId) {
    hr_model::set_enabled(true);
    let mut s = Session::new();
    s.execute("file.new", json!({"width": 709, "height": 1063, "resolution": 300})).unwrap();
    let a = s.active().unwrap().doc.artboards()[0].0;
    let b = LayerId(s.execute("layer.new.artboard", json!({"rect": [900, 0, 709, 1063]})).unwrap()["layer"].as_u64().unwrap());
    (s, a, b)
}

fn doc(s: &Session) -> &Document {
    &s.active().unwrap().doc
}

fn bleed_on(s: &mut Session, board: LayerId, mm: f64) {
    s.execute("layer.select", json!({"layer": board.0})).unwrap();
    s.execute("view.newBleedGuide", json!({"bleed": mm, "color": "magenta"})).unwrap();
}

/// How many guides board number `i` has, and how many of those are magenta.
fn guides_of(d: &Document, i: usize) -> (usize, usize) {
    let id = d.artboards()[i].0;
    let own: Vec<_> = d.guides.hr_boards.iter().filter(|g| g.board == id).collect();
    (own.len(), own.iter().filter(|g| d.guides.color(g.vertical, g.position) == Some([255, 0, 255])).count())
}

fn reopened(d: &Document) -> Document {
    import("a.psd", &export(d, "a.psd", &ExportOptions::default()).unwrap().bytes).unwrap().document
}

#[test]
fn side_by_side_boards_each_get_four_bleed_guides_and_keep_them_in_a_psd() {
    let (mut s, a, b) = two_boards();
    bleed_on(&mut s, a, 3.0);
    bleed_on(&mut s, b, 3.0);
    let d = doc(&s).clone();
    assert_eq!((guides_of(&d, 0), guides_of(&d, 1)), ((4, 4), (4, 4)));
    let back = reopened(&d);
    assert_eq!((guides_of(&back, 0), guides_of(&back, 1)), ((4, 4), (4, 4)), "{:?}", back.guides);
    // Changed after opening: the kept blocks must not point at the wrong guides.
    let mut t = Session::new();
    t.add_document(back, None);
    let first = doc(&t).artboards()[0].0;
    t.execute("layer.select", json!({"layer": first.0})).unwrap();
    t.execute("view.deleteGuide", json!({"orientation": "vertical", "index": 0})).unwrap();
    let again = reopened(doc(&t));
    assert_eq!((guides_of(&again, 0).0, guides_of(&again, 1).0), (guides_of(doc(&t), 0).0, guides_of(doc(&t), 1).0));
    assert_eq!(guides_of(&again, 0).0 + guides_of(&again, 1).0, 7);
}

#[test]
fn a_pdf_has_the_trim_line_only_while_the_bleed_guides_give_one() {
    let (mut s, a, b) = two_boards();
    let pdf = |s: &Session| {
        let r = export(doc(s), "a.pdf", &ExportOptions::default()).unwrap();
        (String::from_utf8_lossy(&r.bytes).into_owned(), r.warnings)
    };
    assert!(!pdf(&s).0.contains("TrimBox"));
    bleed_on(&mut s, b, 5.0);
    bleed_on(&mut s, b, 3.0); // the latest one counts
    let (text, _) = pdf(&s);
    assert_eq!(text.matches("/TrimBox").count(), 1, "only the board with bleed guides");
    let at = text.find("/TrimBox [").unwrap() + 10;
    let v: Vec<f64> = text[at..].split(']').next().unwrap().split(' ').map(|n| n.parse().unwrap()).collect();
    let mm = |pt: f64| pt * 25.4 / 72.0;
    assert!((mm(v[0]) - 3.0).abs() < 0.01 && (mm(v[1]) - 3.0).abs() < 0.01, "{v:?}");
    assert!((mm(v[2] - v[0]) - 54.0).abs() < 0.1 && (mm(v[3] - v[1]) - 84.0).abs() < 0.1, "{v:?}");

    // Every way the app saves one board, and Artboards to PDF.
    let (one, _) = photocraft_engine::file_cmds::for_file(doc(&s), "a.pdf", None);
    assert!(matches!(trim(&one, b), Trim::At(_)));
    let path = std::env::temp_dir().join(format!("hr-bleed-{}.pdf", std::process::id()));
    s.execute("file.export.artboardsToPdf", json!({"path": path.to_str().unwrap()})).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    let _ = std::fs::remove_file(&path);
    assert_eq!(String::from_utf8_lossy(&bytes).matches("/TrimBox").count(), 1);

    // It follows a moved board and Image Size, and survives .imagine.
    s.execute("layer.artboard.set", json!({"layer": b.0, "rect": [1000, 40, 709, 1063], "moveContents": true})).unwrap();
    assert!(matches!(trim(doc(&s), b), Trim::At(_)));
    s.execute("image.imageSize", json!({"width": 355, "height": 532})).unwrap();
    assert!(matches!(trim(doc(&s), b), Trim::At(_)), "{:?}", doc(&s).guides);
    let kept = import("a.imagine", &export(doc(&s), "a.imagine", &ExportOptions::default()).unwrap().bytes).unwrap().document;
    assert_eq!(kept.artboards().iter().filter(|x| matches!(trim(&kept, x.0), Trim::At(_))).count(), 1);

    // A resized board: no wrong trim line, and the save says so.
    let r = doc(&s).layer(b).unwrap().artboard().unwrap().rect;
    s.execute("layer.artboard.set", json!({"layer": b.0, "rect": [r.x0, r.y0, r.width() + 100, r.height()]})).unwrap();
    assert_eq!(trim(doc(&s), b), Trim::Uneven);
    let (text, warnings) = pdf(&s);
    assert!(!text.contains("TrimBox") && warnings.iter().any(|w| w.contains("New Bleed Guide")), "{warnings:?}");
    assert_eq!(trim(doc(&s), a), Trim::None);
}

/// The numbers of `/{key} [...]` in the first page of `pdf`.
fn page_box(pdf: &str, key: &str) -> Vec<f64> {
    let at = pdf.find(&format!("/{key} [")).unwrap() + key.len() + 3;
    pdf[at..].split(']').next().unwrap().split(' ').map(|n| n.parse().unwrap()).collect()
}

fn near(a: &[f64], b: &[f64]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.05)
}

#[test]
fn a_print_of_many_metres_gets_the_scale_and_ppi_asked_for() {
    use photocraft_doc::{ColorMode, SampleType, Size};
    use photocraft_io::pdf::hr_output::{PdfPage, sheet};
    let mut d = Document::new("wall", Size::new(42605, 9156), ColorMode::Rgb, SampleType::U8);
    d.resolution_dpi = 72.0;
    let page = |scale, ppi| sheet(&d, LayerId(0), "", d.bounds(), &PdfPage { scale, ppi: Some(ppi), ..Default::default() });
    let s = page(10.0, 100.0).unwrap();
    assert_eq!(s.pixels, (5917, 1272));
    assert!(near(&[s.mm.0, s.mm.1], &[1503.0, 323.0]), "{:?}", s.mm);
    assert!(!s.large() && s.warnings.is_empty());
    // Past 5080 mm the page counts in bigger units, and the save says so.
    let s = page(1.0, 72.0).unwrap();
    assert!(s.large() && s.paper().0 <= 14400.0 && s.warnings.len() == 1, "{s:?}");
    assert_eq!(s.pixels, (42605, 9156));
    assert!(page(1.0, 9999.0).is_err() && page(0.0, 72.0).is_err() && page(f64::NAN, 72.0).is_err() && page(1.0, f64::NAN).is_err());
}

#[test]
fn pdf_options_scale_the_page_and_its_bleed_and_leave_the_document_alone() {
    use photocraft_io::ImportOptions;
    use photocraft_io::pdf::hr_output::PdfPage;
    let (mut s, a, _) = two_boards();
    bleed_on(&mut s, a, 3.0);
    s.execute("layer.new.layer", json!({})).unwrap();
    s.execute("edit.fill", json!({"contents": "color", "color": "#2060a0"})).unwrap();
    let before = doc(&s).clone();
    let (one, _) = photocraft_engine::file_cmds::for_file(doc(&s), "a.pdf", None);
    let save = |page| export(&one, "a.pdf", &ExportOptions { pdf_page: page, ..Default::default() }).unwrap().bytes;
    let mm = 72.0 / 25.4;

    let half = save(PdfPage { scale: 2.0, ppi: Some(100.0), ..Default::default() });
    let text = String::from_utf8_lossy(&half);
    assert!(near(&page_box(&text, "MediaBox"), &[0.0, 0.0, 30.015 * mm, 45.0 * mm]), "{:?}", page_box(&text, "MediaBox"));
    assert!((page_box(&text, "TrimBox")[0] - 1.5 * mm).abs() < 0.02);
    assert!(text.contains("/Width 118 /Height 177"));

    let cut = save(PdfPage { scale: 1.0, ppi: Some(150.0), bleed: false, ..Default::default() });
    let text = String::from_utf8_lossy(&cut);
    assert!(near(&page_box(&text, "MediaBox")[2..], &[54.03 * mm, 84.0 * mm]), "{:?}", page_box(&text, "MediaBox"));
    assert!(!text.contains("TrimBox"));

    // The picture still fills the page, edge to edge.
    for (bytes, dpi) in [(half, 100.0), (cut, 150.0)] {
        let back = photocraft_io::import_with_options("a.pdf", &bytes, &ImportOptions { pdf_dpi: dpi, ..Default::default() }).unwrap().document;
        let px = photocraft_compose::flatten(&back);
        let (w, h) = (back.size.width as usize, back.size.height as usize);
        for (x, y) in [(1, 1), (w - 2, 1), (1, h - 2), (w - 2, h - 2), (w / 2, h / 2)] {
            let c = px.px[y * w + x];
            assert!((c[0] - 0.125).abs() < 0.03 && (c[2] - 0.627).abs() < 0.03, "{x},{y} of {w}x{h}: {c:?}");
        }
    }
    assert_eq!(doc(&s).size, before.size);
    assert_eq!(doc(&s).resolution_dpi, before.resolution_dpi);

    let path = std::env::temp_dir().join(format!("hr-pdf-page-{}.pdf", std::process::id()));
    let ask = |s: &mut Session, p: serde_json::Value| {
        let mut all = json!({"path": path.to_str().unwrap()});
        all.as_object_mut().unwrap().extend(p.as_object().unwrap().clone());
        s.execute("file.saveACopy", all)
    };
    ask(&mut s, json!({"pdfScale": 2, "pdfPpi": 100})).unwrap();
    assert!(String::from_utf8_lossy(&std::fs::read(&path).unwrap()).contains("/Width 118 /Height 177"));
    let _ = std::fs::remove_file(&path);
    for bad in [json!({"pdfScale": 0}), json!({"pdfScale": "1:10"}), json!({"pdfPpi": -5}), json!({"pdfBleed": 1})] {
        assert!(ask(&mut s, bad.clone()).is_err(), "{bad}");
    }
    assert!(!path.exists());
}

/// Magnus's first real print: one of several artboards, 3230 x 3230 mm at 1:1.
#[test]
fn a_large_artboard_among_others_keeps_its_size_and_trim_line() {
    use photocraft_io::pdf::hr_output::PdfPage;
    hr_model::set_enabled(true);
    let mut s = Session::new();
    s.execute("file.new", json!({"width": 9156, "height": 9156, "resolution": 72})).unwrap();
    let b = LayerId(s.execute("layer.new.artboard", json!({"rect": [9400, 0, 9156, 9156]})).unwrap()["layer"].as_u64().unwrap());
    s.execute("layer.new.artboard", json!({"rect": [18800, 0, 9156, 9156]})).unwrap();
    bleed_on(&mut s, b, 10.0);
    let page = PdfPage { ppi: Some(72.0), ..Default::default() };
    let (one, _) = photocraft_engine::file_cmds::for_file(doc(&s), "a.pdf", Some(&page));
    let bytes = export(&one, "a.pdf", &ExportOptions { pdf_page: page, ..Default::default() }).unwrap().bytes;
    let text = String::from_utf8_lossy(&bytes);
    let mm = 72.0 / 25.4;
    assert!(near(&page_box(&text, "MediaBox"), &[0.0, 0.0, 9156.0, 9156.0]), "3230 mm");
    assert!(near(&page_box(&text, "BleedBox"), &[0.0, 0.0, 9156.0, 9156.0]));
    assert!(near(&page_box(&text, "TrimBox"), &[10.0 * mm, 10.0 * mm, 9156.0 - 10.0 * mm, 9156.0 - 10.0 * mm]), "{:?}", page_box(&text, "TrimBox"));
    assert!(!text.contains("UserUnit"));
}
