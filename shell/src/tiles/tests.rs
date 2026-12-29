//! The rule, on icons drawn here, and files that are no icons.

use resvg::tiny_skia::Pixmap;

use crate::color::Lab;
use crate::draw::{Kind, Look, tile};
use crate::make;
use crate::picture::Source;

fn svg(inside: &str) -> Vec<u8> {
    format!(
        "<svg xmlns='http://www.w3.org/2000/svg' xmlns:xlink='http://www.w3.org/1999/xlink' \
         width='128' height='128'>{inside}</svg>"
    )
    .into_bytes()
}

fn drawn(inside: &str) -> (Pixmap, Kind) {
    let source = Source::read(&svg(inside)).unwrap();
    tile(&source, Look::from_palette()).unwrap()
}

fn color(picture: &Pixmap, x: f32, y: f32) -> Lab {
    let at = |part: f32| (part * 512.0) as u32;
    let color = picture.pixel(at(x), at(y)).unwrap().demultiply();
    assert_eq!(color.alpha(), 255, "at {x}, {y}");
    Lab::new([color.red(), color.green(), color.blue()])
}

/// Just inside the tile's top left corner, where a circle has nothing.
const CORNER: f32 = 0.14;

#[test]
fn every_tile_has_the_same_shape() {
    let shape = |picture: &Pixmap| -> Vec<u8> {
        picture.pixels().iter().map(|pixel| pixel.alpha()).collect()
    };
    let (square, _) = drawn("<rect width='128' height='128' rx='20' fill='#3584e4'/>");
    for other in [
        "<circle cx='64' cy='64' r='60' fill='#e01b24'/>",
        "<path d='M10 60h100v8H10z' fill='#fff'/>",
        "<rect x='40' y='30' width='50' height='50' rx='9' fill='#111'/>",
    ] {
        assert!(shape(&drawn(other).0) == shape(&square), "{other}");
    }
    assert_eq!(square.pixel(0, 0).unwrap().alpha(), 0);
}

#[test]
fn a_tile_stays_one() {
    let (picture, kind) = drawn(
        "<rect x='8' y='8' width='112' height='112' rx='24' fill='#3584e4'/>\
         <circle cx='64' cy='64' r='20' fill='#fff'/>",
    );
    assert_eq!(kind, Kind::Whole);
    // Its own blue to the corner.
    let blue = Lab::new([0x35, 0x84, 0xe4]);
    assert!(color(&picture, CORNER, CORNER).distance(blue) < 0.05);
    assert!(color(&picture, 0.5, 0.5).l > 0.99);
}

#[test]
fn a_circle_becomes_a_tile() {
    let (picture, kind) = drawn("<circle cx='64' cy='64' r='56' fill='#2ec27e'/>");
    assert_eq!(kind, Kind::Whole);
    let green = Lab::new([0x2e, 0xc2, 0x7e]);
    assert!(color(&picture, CORNER, CORNER).distance(green) < 0.05);
    // But a ring is a drawing, and so is a circle with different colors at its edge.
    let (_, kind) =
        drawn("<circle cx='64' cy='64' r='50' fill='none' stroke='#2ec27e' stroke-width='12'/>");
    assert_ne!(kind, Kind::Whole);
}

#[test]
fn black_and_white_can_both_be_seen() {
    let shape = "<path d='M64 10 118 118H10z' fill='COLOR'/>";
    let (white, kind) = drawn(&shape.replace("COLOR", "#fff"));
    assert_eq!(kind, Kind::OnDark);
    let (black, kind) = drawn(&shape.replace("COLOR", "#000"));
    assert_eq!(kind, Kind::OnLight);
    for picture in [white, black] {
        let differ = color(&picture, 0.5, 0.6).l - color(&picture, CORNER, CORNER).l;
        assert!(differ.abs() > 0.4, "{differ}");
    }
}

#[test]
fn a_black_tile_can_be_seen_on_the_dock() {
    let (picture, kind) = drawn(
        "<rect width='128' height='128' rx='28' fill='#000'/>\
         <path d='M30 40l20 20-20 20' stroke='#fff' stroke-width='8' fill='none'/>",
    );
    assert_eq!(kind, Kind::Whole);
    // The dock is #171717, L 0.2.
    assert!(color(&picture, 0.5, 0.2).l > 0.3);
}

#[test]
fn empty_margins_do_not_count() {
    let star = |place: &str| {
        let star = "<path d='M50 0 65 35 100 38 73 62 82 100 50 78 18 100 27 62 0 38 35 35z' fill='#f5c211'/>";
        drawn(&format!("<g transform='{place}'>{star}</g>")).0
    };
    let (large, small) = (star("translate(14 14)"), star("translate(5 60) scale(.4)"));
    let light = |picture: &Pixmap| {
        let bright = picture.pixels().iter().filter(|pixel| pixel.red() > 200);
        bright.count() as f32
    };
    assert!((light(&large) / light(&small) - 1.0).abs() < 0.05);
    assert!(color(&small, 0.5, 0.5).l > 0.7);
}

#[test]
fn many_colors_get_a_gray_plate() {
    let (picture, kind) = drawn(
        "<path d='M10 10h50v50H10z' fill='#e01b24'/><path d='M68 10h50v50H68z' fill='#33d17a'/>\
         <path d='M10 68h50v50H10z' fill='#3584e4'/><circle cx='93' cy='93' r='25' fill='#f6d32d'/>",
    );
    assert_ne!(kind, Kind::Whole);
    assert!(color(&picture, 0.5, 0.09).chroma() < 0.01);
    // One color shades it.
    let (picture, _) = drawn("<path d='M64 10 118 118H10z' fill='#62a0ea'/>");
    assert!(color(&picture, 0.5, 0.09).chroma() > 0.03);
}

#[test]
fn bad_files_give_nothing() {
    let mut huge = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    huge.extend([0, 0, 0x2e, 0xe0, 0, 0, 0x2e, 0xe0, 8, 6, 0, 0, 0]);
    let small = Pixmap::new(16, 16).unwrap().encode_png().unwrap();
    let nothing = Pixmap::new(64, 64).unwrap().encode_png().unwrap();
    let cases: [(&str, Vec<u8>); 9] = [
        ("empty", Vec::new()),
        ("text", b"not a picture".to_vec()),
        ("cut off", small[..30].to_vec()),
        ("too large", huge),
        ("too small", small),
        ("nothing to see", nothing),
        ("empty svg", svg("")),
        (
            "another file",
            svg("<image width='128' height='128' xlink:href='/etc/passwd'/>"),
        ),
        (
            "text in it",
            svg("<rect width='99' height='99'/><text y='50'>Hi</text>"),
        ),
    ];
    // Ten times ten times ten... of one letter.
    let more = (1..10).map(|i| format!("<!ENTITY e{i} '{}'>", format!("&e{};", i - 1).repeat(10)));
    let bomb = format!(
        "<!DOCTYPE svg [<!ENTITY e0 'x'>{}]><svg xmlns='http://www.w3.org/2000/svg'>&e9;</svg>",
        more.collect::<String>()
    );
    assert!(make(bomb.as_bytes()).is_err());
    for (name, data) in cases {
        assert!(make(&data).is_err(), "{name}");
    }
}

#[test]
fn an_old_svg_is_fine() {
    let line = b"<?xml version='1.0'?><!DOCTYPE svg PUBLIC '-//W3C//DTD SVG 1.1//EN' \
        'http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd'>";
    let icon = svg("<circle cx='64' cy='64' r='60' fill='#e01b24'/>");
    assert!(make(&[&line[..], &icon].concat()).is_ok());
    // Notes that drawing programs leave beside the picture, or hidden in it.
    for note in [
        "<text y='400'>16x16</text>",
        "<g style='display: none'><text y='9'>Hicolor</text></g>",
    ] {
        let icon = svg(&format!("<circle cx='64' cy='64' r='60'/>{note}"));
        assert!(make(&icon).is_ok(), "{note}");
    }
}

#[test]
fn makes_all_sizes() {
    let pictures = make(&svg("<circle cx='64' cy='64' r='60' fill='#e01b24'/>")).unwrap();
    for (picture, size) in pictures.iter().zip(crate::update::SIZES) {
        assert_eq!(Pixmap::decode_png(picture).unwrap().width(), size);
    }
    // The smallest is the icon itself: a circle has nothing near its corner.
    let small = Pixmap::decode_png(&pictures[0]).unwrap();
    assert_eq!(small.pixel(1, 1).unwrap().alpha(), 0);
    let tile = Pixmap::decode_png(&pictures[1]).unwrap();
    assert_eq!(tile.pixel(11, 11).unwrap().alpha(), 255);
}
