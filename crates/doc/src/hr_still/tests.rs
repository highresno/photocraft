use super::*;
use crate::{LayerMask, Size, Timeline};
use photocraft_color::{ColorMode, PixelFormat, SampleType};

fn picture(x: i32) -> Surface {
    let mut s = Surface::new(PixelFormat::RGBA8);
    s.write_pixel(x, 0, &[1.0, 0.0, 0.0, 1.0]);
    s
}

fn drawing(x: i32, start: u32, len: u32) -> Layer {
    let mut l = Layer::new("d", LayerContent::Raster(picture(x)));
    let mut m = LayerMask::reveal_all();
    m.enabled = false;
    l.mask = Some(m);
    l.xmp = Some(std::sync::Arc::from(format!("<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"><rdf:Description rdf:about=\"\" xmlns:hrphoto=\"https://github.com/highresno/photocraft/ns/1.0/\" hrphoto:cell=\"{start},{len}\"/></rdf:RDF></x:xmpmeta>")));
    l
}

fn doc(layers: Vec<Layer>, frame: usize) -> Document {
    let mut d = Document::new("d", Size::new(8, 8), ColorMode::Rgb, SampleType::U8);
    d.layers = layers;
    let mut t = Timeline::new(20, 24.0);
    t.current = frame;
    d.timeline = Some(t);
    d
}

#[test]
fn a_layer_drawn_per_frame_keeps_every_drawing_in_a_group() {
    let mut g = Layer::group("Walk", vec![drawing(0, 0, 4), drawing(1, 4, 6)]);
    g.mask = g.children().and_then(|c| c[1].mask.clone()).map(|m| LayerMask { enabled: true, ..m });
    g.xmp = drawing(0, 0, 1).xmp.map(|x| std::sync::Arc::from(x.replace("hrphoto:cell=\"0,1\"", "hrphoto:layerType=\"frames\" hrphoto:newDrawing=\"copy\"")));
    g.children_mut().unwrap()[0].visible = true;
    g.children_mut().unwrap()[0].opacity = 0.25; // saved showing faintly
    let mut d = doc(vec![g], 5);
    make_still(&mut d);
    assert!(d.timeline.is_none());
    let g = &d.layers[0];
    assert!(g.xmp.is_none() && g.mask.is_none());
    let ch = g.children().unwrap();
    assert_eq!(ch.iter().map(|l| (l.visible, l.opacity)).collect::<Vec<_>>(), [(false, 1.0), (true, 1.0)]);
    assert!(ch.iter().all(|l| l.xmp.is_none() && l.mask.as_ref().is_some_and(|m| m.enabled)));
}

#[test]
fn a_video_layer_keeps_the_frames_painted_on() {
    let film: Vec<Surface> = (0..4).map(picture).collect();
    let mut frames = film.clone();
    frames[1].write_pixel(5, 5, &[0.0, 1.0, 0.0, 1.0]);
    let mut l = Layer::new("Clip", LayerContent::Raster(film[2].clone()));
    l.clipped = true;
    l.video = Some(VideoData { original_frames: Some(film), source: VideoSource::File { path: "a.gif".into() }, ..VideoData::new(frames.clone(), 24.0) });
    let mut d = doc(vec![Layer::raster("Base", PixelFormat::RGBA8), l], 2);
    make_still(&mut d);
    let names: Vec<&str> = d.layers.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(names, ["Base", "Clip Frames", "Clip"]);
    assert!(d.layers.iter().all(|l| l.video.is_none()));
    let kept = &d.layers[1];
    assert!(!kept.visible && kept.clipped);
    let ch = kept.children().unwrap();
    assert_eq!(ch.len(), 1, "footage nobody painted on is left out");
    assert_eq!(ch[0].source_surface().unwrap().pixel(5, 5)[1], 1.0);
}

#[test]
fn other_frames_masks_become_channels_once() {
    let mask = |x: i32| {
        let mut s = Surface::new(PixelFormat::GRAY8);
        s.write_pixel(x, 0, &[1.0]);
        s
    };
    let (a, b) = (mask(0), mask(1));
    let c = mask_channels("Sky", Some(&a), [a.clone(), b.clone(), b]);
    assert_eq!(c.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["Sky Mask 1"]);
}
