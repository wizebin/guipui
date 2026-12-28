use std::sync::Arc;
use std::thread;

use guipui::geometry::Size;
use guipui::paint::image::{LeftOut, Pixmap, Svg};

const RED: &str =
    "<svg xmlns='http://www.w3.org/2000/svg' width='4' height='4'><rect width='4' height='4' fill='red'/></svg>";

fn holding(link: &str) -> Svg {
    let text = format!(
        "<svg xmlns='http://www.w3.org/2000/svg' width='4' height='4'><image href=\"{link}\" width='4' height='4'/></svg>"
    );
    Svg::parse(text.as_bytes()).expect("it's valid")
}

#[test]
fn an_svg_cannot_show_another_file() {
    let folder = std::env::temp_dir().join(format!("guipui-svg-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("a temporary folder can be made");
    let file = folder.join("other.svg");
    std::fs::write(&file, RED).expect("it writes");
    let shown = holding(&file.display().to_string()).raster(4, 4);
    std::fs::remove_dir_all(&folder).ok();
    assert_eq!(shown.pixel(1, 1), [0, 0, 0, 0]);
}

#[test]
fn a_picture_inside_the_svg_itself_still_shows() {
    let inside = format!("data:image/svg+xml;utf8,{}", RED.replace('<', "%3C").replace('>', "%3E"));
    assert_eq!(holding(&inside).raster(4, 4).pixel(1, 1), [255, 0, 0, 255]);
}

#[test]
fn a_picture_claiming_to_be_enormous_is_refused() {
    let mut huge = Pixmap::new(1, 1).encode_png().expect("it encodes");
    huge[16..24].copy_from_slice(&[0, 1, 0, 0, 0, 1, 0, 0]);
    assert!(Pixmap::decode_png(&huge).is_err());
}

#[test]
fn a_picture_is_made_smaller_only_when_it_has_to_be() {
    let picture = Pixmap::picture(4, 2, [[1; 4], [2; 4], [3; 4], [4; 4], [5; 4], [6; 4], [7; 4], [8; 4]].concat());
    assert_eq!((picture.fitted(4).width, picture.fitted(4).height), (4, 2));
    let half = picture.fitted(2);
    assert_eq!((half.width, half.height, half.pixel(1, 0)), (2, 1, [3; 4]));
}

#[test]
fn an_svg_says_what_of_it_is_not_drawn() {
    let left_out = |inside: &str| {
        let whole = format!("<svg xmlns='http://www.w3.org/2000/svg' width='4' height='4'>{inside}</svg>");
        Svg::parse(whole.as_bytes()).expect("it's valid").left_out()
    };
    assert_eq!(left_out("<rect width='4' height='4'/>"), LeftOut::default());
    assert_eq!(left_out("<g><text>Hello</text></g>"), LeftOut { words: true, pictures: false });
    assert_eq!(left_out("<image href='data:image/png;base64,AAAA'/>"), LeftOut { words: false, pictures: true });
}

#[test]
fn a_drawing_prepared_on_another_thread_is_the_one_shown() {
    let drawing = Arc::new(Svg::parse(RED.as_bytes()).expect("it's valid"));
    let other = drawing.clone();
    thread::spawn(move || other.prepare(Size::new(10.0, 10.0), 1.5)).join().expect("it draws");
    assert!(Arc::ptr_eq(&drawing.raster(15, 15), &drawing.raster(15, 15)));
}
