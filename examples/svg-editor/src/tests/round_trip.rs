use std::collections::HashSet;

use kurbo::{Rect, Vec2};

use super::support::{VARIED, drawing};
use crate::document::Document;
use crate::operate::Spot;
use crate::operate::arrange::{Step, bounds, delete, move_by, reorder};
use crate::operate::exchange::{Landing, export, import};
use crate::operate::painting::{Channel, Coat, coat, coat_of};
use crate::render::{Job, Renderer, Typefaces, Window};
use crate::values::Ink;
use crate::xml::{Key, parse};

fn key_of(document: &Document, id: &str) -> Key {
    document.by_id(id).expect("the id is there").key
}

#[test]
fn saving_untouched_changes_not_one_byte() {
    let others = [
        "<svg xmlns='http://www.w3.org/2000/svg'/>",
        "\u{feff}<svg xmlns=\"http://www.w3.org/2000/svg\"\n\twidth = \"5\" ><g ></g >\r\n<rect/></svg >\n\n",
        "<svg:svg xmlns:svg=\"http://www.w3.org/2000/svg\"><svg:rect width=\"1\" height=\"2\"/></svg:svg>",
        "<svg xmlns=\"http://www.w3.org/2000/svg\"><text>a &lt; b &#x41; <![CDATA[<raw> & ]]></text><path d=\"M0 0&#10;L1 1\"/></svg>",
        "<svg xmlns=\"http://www.w3.org/2000/svg\"><image href=\"data:image/png;base64,AAAA\" style=\"a:url(data:x;y);b:c\"/></svg>",
    ];
    for text in others.into_iter().chain([VARIED]) {
        assert_eq!(Document::parse(text).expect("it parses").write(), text);
    }
}

fn changed_lines<'a>(before: &'a str, after: &'a str) -> Vec<&'a str> {
    let kept: HashSet<&str> = before.lines().collect();
    after.lines().filter(|line| !kept.contains(line)).collect()
}

#[test]
fn an_edit_leaves_everything_else_as_it_was() {
    let mut drawing = drawing(VARIED);
    let wave = key_of(drawing.document(), "wave");
    coat(&mut drawing, &[wave], Channel::Stroke, &Coat::Solid(Ink::rgb(1, 2, 3))).expect("it paints");
    let after = drawing.document().write();
    let changed = changed_lines(VARIED, &after);
    assert_eq!(changed.len(), 1, "{changed:?}");
    assert!(changed[0].contains("a20 30 15 0 1 40 0 h10v-20z"), "path data nobody edited stays as written");
    assert!(changed[0].contains("stroke:#010203"), "{}", changed[0]);

    let bigbox = key_of(drawing.document(), "box");
    move_by(&mut drawing, &[bigbox], Vec2::new(5.0, 5.0)).expect("it moves");
    assert_eq!(changed_lines(VARIED, &drawing.document().write()).len(), 2);
    assert!(drawing.document().write().contains("<!ENTITY brand \"#336699\">"));
}

#[test]
fn deleting_and_reordering_keep_the_rest() {
    let mut drawing = drawing(VARIED);
    let wave = key_of(drawing.document(), "wave");
    reorder(&mut drawing, &[wave], Step::ToFront).expect("it goes to the front");
    let after = drawing.document().write();
    assert!(changed_lines(VARIED, &after).is_empty(), "the same lines in another order");
    assert_eq!(after.lines().count(), VARIED.lines().count());
    delete(&mut drawing, &[wave]).expect("it goes");
    let after = drawing.document().write();
    assert!(!after.contains("id=\"wave\"") && !after.contains("id=\"sun\""), "with the gradient only it used");
    assert!(after.contains("<?keep me?>") && after.contains("<unknown thing=\"1\"><inner/></unknown>"));
    assert!(after.contains("<!-- the end -->"));
}

#[test]
fn a_part_saved_by_itself_holds_what_it_needs() {
    let mut drawing = drawing(VARIED);
    let big = key_of(drawing.document(), "big");
    let around = bounds(&drawing.scene(), &[big]).expect("it has a size");
    let part = export(&mut drawing, &[big]).expect("it's written");
    let part = Document::parse(&part).expect("the part is a drawing");
    for id in ["big", "sky", "base", "box"] {
        assert!(part.by_id(id).is_some(), "{id} came along");
    }
    assert!(part.by_id("sun").is_none(), "and nothing it doesn't use");
    assert!(part.write().contains(".soft"), "its style sheet did too");
    assert!(part.page().contains_rect(around), "and the page fits it");
    assert!(part.write().contains("#336699"), "names declared in the old header are spelled out");
}

#[test]
fn bringing_a_drawing_in_mixes_up_neither() {
    let first = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><style>.cls-1{fill:red}</style><defs><linearGradient id="a"><stop stop-color="red"/></linearGradient></defs><rect class="cls-1" width="5" height="5"/><rect id="b" fill="url(#a)" width="2" height="2"/></svg>"##;
    let second = r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:own="urn:own" viewBox="0 0 20 20" width="40" height="40" fill="none"><style>.cls-1{fill:blue}.cls-12{fill:lime}</style><defs><linearGradient id="a"><stop stop-color="blue"/></linearGradient></defs><rect class="cls-1" width="5" height="5" own:tag="x"/><rect id="b" fill="url(#a)" width="2" height="2"/><use href="#b"/></svg>"##;
    let mut drawing = drawing(first);
    let landing = Landing::Centred((5.0, 5.0).into());
    let made = import(&mut drawing, second, Spot::default(), &landing, Some("second")).expect("it comes in");
    assert_eq!(made.len(), 1);
    let scene = drawing.scene();
    let inside: Vec<Key> = scene.within(made[0]).iter().skip(1).map(|item| item.key).collect();
    assert_eq!(coat_of(&drawing, inside[0], Channel::Fill), Ok(Coat::Solid(Ink::rgb(0, 0, 255))));
    let Ok(Coat::Gradient(gradient)) = coat_of(&drawing, inside[1], Channel::Fill) else { panic!("its own gradient") };
    assert_eq!(gradient.stops[0].ink, Ink::rgb(0, 0, 255));
    assert_eq!(coat_of(&drawing, scene.items[0].key, Channel::Fill), Ok(Coat::Solid(Ink::rgb(255, 0, 0))));
    let text = drawing.document().write();
    assert!(text.contains("xmlns:own=\"urn:own\"") && text.contains("href=\"#b-2\"") && text.contains(".cls-12{"));
    let mut ids = HashSet::new();
    drawing.document().root().for_each(&mut |element| {
        if let Some(id) = element.id() {
            assert!(ids.insert(id.to_owned()), "{id} is there twice");
        }
    });
    let square = bounds(&scene, &[inside[0]]).expect("it has a size");
    assert_eq!(square, Rect::new(-15.0, -15.0, -5.0, -5.0), "at its own size, twice its units, about the middle");
}

#[test]
fn bad_files_are_refused_and_never_panic() {
    let bad = [
        "",
        "hello",
        "<svg",
        "<svg>",
        "<svg></g>",
        "<svg a='1' a='2'/>",
        "<svg a=1/>",
        "<svg><!-- </svg>",
        "<html/>",
        "<svg/><svg/>",
        "<!DOCTYPE svg [",
        "<svg><![CDATA[</svg>",
        "<svg b=\"",
        "< svg/>",
        "<svg></svg",
        "<?xml",
        "&",
    ];
    for text in bad {
        assert!(Document::parse(text).is_err(), "{text:?}");
    }
    let deep = format!("<svg>{}{}</svg>", "<g>".repeat(100_000), "</g>".repeat(100_000));
    assert!(Document::parse(&deep).is_err());
    assert!(Document::read(&[0xff, 0xfe, 0x00]).is_err());
    // Cut anywhere, it's either refused or read. Neither may panic.
    for end in (0..VARIED.len()).filter(|end| VARIED.is_char_boundary(*end)) {
        parse(&VARIED[..end]).ok();
    }
    let odd = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="a b 0 -1" width="nan" height="-3"><rect width="1e999" height="x"/><path d="M"/><path d="Lz zz1"/><polygon points="1 2 3"/><circle r="-4"/><g transform="scale(0)"><rect width="1" height="1"/></g><path d="M1 1A0 0 0 0 1 1 1z" transform="matrix(1 1 1)"/><linearGradient id="loop" href="#loop"/><rect fill="url(#loop)" width="3" height="3"/><use href="#self" id="self"/></svg>"##;
    let mut odd = drawing(odd);
    let scene = odd.scene();
    let keys: Vec<Key> = scene.items.iter().map(|item| item.key).collect();
    keys.iter().for_each(|key| drop(coat_of(&odd, *key, Channel::Fill)));
    move_by(&mut odd, &keys, Vec2::new(3.0, 4.0)).ok();
    export(&mut odd, &keys).ok();
}

fn painted(text: &str) -> Vec<u8> {
    let document = Document::parse(text).expect("it parses");
    let window = Window { corner: document.page().origin(), scale: 1.0, width: 40, height: 40 };
    let frame = Renderer::new(Typefaces::none()).draw(&Job { revision: 1, document, window, split: None });
    assert_eq!(frame.problem, None);
    frame.below.canvas.picture().data.clone()
}

#[test]
fn files_outside_the_drawing_are_never_read() {
    let folder = super::support::Folder::new();
    let secret = folder.0.join("secret.svg");
    std::fs::write(&secret, r#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40"><rect width="40" height="40" fill="red"/></svg>"#)
        .expect("it's written");
    let path = secret.to_string_lossy();
    let empty = painted(r#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40"/>"#);
    for link in [path.to_string(), format!("file://{path}"), "https://example.com/a.svg".to_owned()] {
        let text = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40"><image href="{link}" width="40" height="40"/></svg>"#
        );
        assert_eq!(painted(&text), empty, "{link}");
    }
    let nested = format!(
        "<svg xmlns='http://www.w3.org/2000/svg' width='40' height='40'><image href='{path}' width='40' height='40'/></svg>"
    );
    let encoded: String = nested.bytes().map(|byte| format!("%{byte:02x}")).collect();
    let text = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40"><image href="data:image/svg+xml,{encoded}" width="40" height="40"/></svg>"#
    );
    assert_eq!(painted(&text), empty, "nor from a picture inside it");
}
