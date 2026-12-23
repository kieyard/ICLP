// SPDX-License-Identifier: GPL-2.0-or-later
#![allow(missing_docs)]

use iclp_db::{Document, Library, Shape};
use iclp_geom::{Path, PathEnd, Point, Polygon, Rect};
use iclp_io::picture::{Picture, PictureFormat, png};

const PAPER: [u8; 3] = [250, 250, 247];

fn picture(list: &[(&str, Shape)], visible: &dyn Fn(&str) -> bool) -> Option<Picture> {
    let tech = iclp_tech::bundled("iclp-edu").unwrap();
    let mut doc = Document::new(Library::new("t", 1000));
    let mut ed = doc.edit("draw");
    let id = ed.create_cell("a").unwrap();
    for (layer, s) in list {
        let l = ed.layer(layer);
        ed.add_shape(id, l, s.clone()).unwrap();
    }
    ed.commit();
    Picture::new(doc.library(), id, &tech, visible, &|_| false)
}

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Shape {
    Shape::Rect(Rect::new(x0, y0, x1, y1))
}

/// The colour at a place given as fractions of the picture, from the top left.
fn at(p: &Picture, x: f64, y: f64) -> [u8; 3] {
    let ([w, h], rgba) = p.to_rgba();
    assert_eq!(rgba.len(), w * h * 4);
    let i = ((y * h as f64) as usize * w + (x * w as f64) as usize) * 4;
    [rgba[i], rgba[i + 1], rgba[i + 2]]
}

#[test]
fn the_right_way_up() {
    // Poly along the bottom and up the left-hand side.
    let l = [
        ("poly", rect(0, 0, 1000, 200)),
        ("poly", rect(0, 0, 200, 1000)),
    ];
    let p = picture(&l, &|_| true).unwrap();
    // The layer's red at 60% over the background.
    let red = [234, 129, 128];
    assert_eq!(at(&p, 0.1, 0.1), red);
    assert_eq!(at(&p, 0.9, 0.9), red);
    assert_eq!(at(&p, 0.9, 0.1), PAPER);
    assert_eq!(at(&p, 0.001, 0.001), PAPER, "there is a margin");
}

#[test]
fn overlapping_shapes_are_merged() {
    let l = [
        ("poly", rect(0, 0, 600, 1000)),
        ("poly", rect(400, 0, 1000, 1000)),
    ];
    let p = picture(&l, &|_| true).unwrap();
    assert_eq!(at(&p, 0.5, 0.5), at(&p, 0.2, 0.5));
    let svg = p.to_svg();
    assert_eq!(svg.matches('Z').count(), 1, "one outline: {svg}");
}

#[test]
fn hidden_and_empty_layers() {
    let l = [
        ("poly", rect(0, 0, 100, 100)),
        ("metal1", rect(0, 0, 900, 100)),
    ];
    let p = picture(&l, &|name| name != "metal1").unwrap();
    let ([w, h], _) = p.to_rgba();
    assert_eq!(w, h, "it fits what can be seen");
    assert!(picture(&l, &|_| false).is_none());
    assert!(picture(&[], &|_| true).is_none());
}

#[test]
fn diagonal_shapes_are_filled() {
    let points = |list: &[(i64, i64)]| list.iter().map(|p| Point::from(*p)).collect::<Vec<_>>();
    // Clockwise and anticlockwise, overlapping.
    let a = Polygon::new(points(&[(0, 0), (1000, 0), (0, 1000)])).unwrap();
    let b = Polygon::new(points(&[(0, 0), (0, 1000), (1000, 0)])).unwrap();
    let l = [("poly", Shape::Polygon(a)), ("poly", Shape::Polygon(b))];
    let p = picture(&l, &|_| true).unwrap();
    assert_ne!(at(&p, 0.3, 0.7), PAPER);
    assert_eq!(at(&p, 0.8, 0.2), PAPER);

    let wire = Path::new(points(&[(0, 0), (1000, 1000)]), 200, PathEnd::Flush).unwrap();
    let p = picture(&[("poly", Shape::Path(wire))], &|_| true).unwrap();
    assert_ne!(at(&p, 0.5, 0.5), PAPER);
    assert_eq!(at(&p, 0.2, 0.2), PAPER);
}

#[test]
fn thin_shapes_do_not_disappear() {
    let l = [
        ("poly", rect(0, 0, 1_000_000, 10)),
        ("poly", rect(0, 0, 10, 1_000_000)),
    ];
    let p = picture(&l, &|_| true).unwrap();
    let (_, rgba) = p.to_rgba();
    let drawn = rgba.chunks(4).filter(|c| c[..3] != PAPER).count();
    assert!(drawn > 2500, "{drawn}");
}

#[test]
fn unknown_layers_are_outlined() {
    let p = picture(&[("66/20", rect(0, 0, 100, 100))], &|_| true).unwrap();
    assert_eq!(at(&p, 0.5, 0.5), PAPER);
    assert!(p.to_svg().contains("fill=\"none\""));
}

#[test]
fn png_files_can_be_read_back() {
    let rgba = [255, 0, 0, 255, 0, 255, 0, 255];
    let bytes = png([2, 1], &rgba).unwrap();
    let mut reader = png::Decoder::new(std::io::Cursor::new(bytes))
        .read_info()
        .unwrap();
    let mut buf = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut buf).unwrap();
    assert_eq!((info.width, info.height), (2, 1));
    assert_eq!(&buf[..8], &rgba);
}

#[test]
fn pictures_are_saved_by_extension() {
    let kind = |p: &str| PictureFormat::from_path(std::path::Path::new(p));
    assert_eq!(kind("a.SVG"), Some(PictureFormat::Svg));
    assert_eq!(kind("a.png"), Some(PictureFormat::Png));
    assert_eq!(kind("a.gds"), None);

    let dir = std::env::temp_dir().join(format!("iclp-picture-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = picture(&[("poly", rect(0, 0, 100, 100))], &|_| true).unwrap();
    p.save(&dir.join("a.svg")).unwrap();
    p.save(&dir.join("a.png")).unwrap();
    assert!(p.save(&dir.join("a.bmp")).is_err());
    let start = |f: &str| std::fs::read(dir.join(f)).unwrap()[..4].to_vec();
    assert_eq!(start("a.svg"), b"<svg");
    assert_eq!(start("a.png"), b"\x89PNG");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn derived_layers_are_drawn_only_when_asked_for() {
    let tech = iclp_tech::bundled("iclp-edu").unwrap();
    let mut doc = Document::new(Library::new("t", 1000));
    let mut ed = doc.edit("draw");
    let id = ed.create_cell("top").unwrap();
    let (ndiff, poly) = (ed.layer("ndiff"), ed.layer("poly"));
    ed.add_shape(id, ndiff, rect(0, 400, 1000, 600)).unwrap();
    ed.add_shape(id, poly, rect(400, 0, 600, 1000)).unwrap();
    ed.commit();
    let middle = |derived: &dyn Fn(&str) -> bool, layers: &dyn Fn(&str) -> bool| {
        let p = Picture::new(doc.library(), id, &tech, layers, derived)?;
        Some(at(&p, 0.5, 0.5))
    };
    let (without, with) = (middle(&|_| false, &|_| true), middle(&|_| true, &|_| true));
    assert_ne!(without.unwrap(), with.unwrap());
    // It doesn't matter whether the layers it comes from are showing.
    assert!(middle(&|_| false, &|_| false).is_none());
    assert!(middle(&|_| true, &|_| false).is_some());
}
