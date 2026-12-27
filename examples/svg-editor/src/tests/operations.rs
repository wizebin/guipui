use kurbo::{Affine, Point, Rect, Vec2};

use super::support::{blank, drawing};
use crate::document::Document;
use crate::editor::Editor;
use crate::gradient::Gradient;
use crate::operate::arrange::{
    Side, Step, align, bounds, delete, duplicate, fit, flip, group, move_by, move_to, reorder, rotate, set_page,
    transform, ungroup,
};
use crate::operate::details::{Details, describe, rename, set_hidden, set_id};
use crate::operate::exchange::{Landing, export, import};
use crate::operate::masking::{Through, mask, release};
use crate::operate::outline::outline;
use crate::operate::painting::{
    Cap, Channel, Coat, Join, coat, coat_of, set_cap, set_dashes, set_join, set_opacity, set_stroke_width,
};
use crate::operate::shapes::{Figure, Look, add_shape, convert_to_path, points_of, set_path};
use crate::operate::{Order, Refusal, Spot};
use crate::render::Typefaces;
use crate::shape::Kind;
use crate::values::Ink;
use crate::xml::Key;

const RED: Ink = Ink::rgb(255, 0, 0);

fn square(x: f64, y: f64, side: f64) -> Figure {
    Figure::Rectangle { area: Rect::new(x, y, x + side, y + side), corner: 0.0 }
}

fn plain(drawing: &mut crate::drawing::Drawing, figure: &Figure) -> Key {
    add_shape(drawing, figure, &Look::default(), &Details::default(), Spot::default()).expect("it's added")
}

fn close(one: Rect, other: Rect) -> bool {
    [one.x0 - other.x0, one.y0 - other.y0, one.x1 - other.x1, one.y1 - other.y1].iter().all(|off| off.abs() < 1e-3)
}

fn around(drawing: &mut crate::drawing::Drawing, key: Key) -> Rect {
    bounds(&drawing.scene(), &[key]).expect("it has a size")
}

#[test]
fn a_small_drawing_is_built_from_operations_alone() {
    let mut editor = Editor::new(Document::blank(400.0, 300.0), Typefaces::none());
    let named = |name: &str, description: &str| Details {
        name: Some(name.to_owned()),
        description: Some(description.to_owned()),
    };
    let look = Look { fill: Some(Coat::Solid(RED)), stroke: Some(Coat::Solid(Ink::BLACK)), stroke_width: Some(3.0) };
    let house = editor
        .perform("add a house", |drawing| {
            let walls =
                add_shape(drawing, &square(100.0, 150.0, 80.0), &look, &named("Walls", "Red"), Spot::default())?;
            let house = group(drawing, &[walls], &named("House", "Where <they> live"))?;
            move_by(drawing, &[house], Vec2::new(10.0, 0.0))?;
            let corners = [(140.0, 90.0), (200.0, 150.0), (80.0, 150.0)].map(Point::from);
            let spot = Spot { parent: Some(house), order: Order::Back };
            add_shape(drawing, &Figure::Triangle { corners }, &look, &named("Roof", "Slanted"), spot)?;
            Ok(house)
        })
        .expect("every step is taken");
    let (entries, selected) = editor.outline();
    assert!(selected.is_empty(), "nothing needed selecting");
    let names: Vec<_> = entries.iter().map(|entry| (entry.name.as_deref().unwrap_or(""), entry.kind)).collect();
    assert_eq!(names, [("House", Kind::Group), ("Roof", Kind::Polygon), ("Walls", Kind::Rect)]);
    assert_eq!(entries[0].description.as_deref(), Some("Where <they> live"));
    assert_eq!((entries[1].parent, entries[2].parent), (Some(house), Some(house)));
    assert_eq!(entries[2].fill, Some(Coat::Solid(RED)));
    assert_eq!(entries[2].bounds, Some(Rect::new(110.0, 150.0, 190.0, 230.0)));
    assert_eq!(entries[1].bounds, Some(Rect::new(80.0, 90.0, 200.0, 150.0)), "placed on the page, whatever its group");
    let text = editor.drawing.document().write();
    assert!(text.contains("<title>House</title><desc>Where &lt;they&gt; live</desc>"), "{text}");
    assert_eq!(editor.undo().as_deref(), Some("add a house"));
    assert!(editor.outline().0.is_empty(), "all of it was one step");
    editor.redo();
    assert_eq!(editor.outline().0[0].key, house, "and ids last through undoing");
}

#[test]
fn a_refused_step_undoes_the_ones_before_it() {
    let mut editor = Editor::new(Document::blank(400.0, 300.0), Typefaces::none());
    let before = editor.drawing.document().write();
    let gone = Key(u64::MAX);
    let done = editor.perform("two things", |drawing| {
        plain(drawing, &square(0.0, 0.0, 5.0));
        add_shape(
            drawing,
            &square(0.0, 0.0, 5.0),
            &Look::default(),
            &Details::default(),
            Spot { parent: Some(gone), ..Spot::default() },
        )
    });
    assert_eq!(done, Err(Refusal::NoSuchParent(gone)));
    assert_eq!(editor.drawing.document().write(), before);
    assert_eq!(editor.undo(), None);
}

#[test]
fn wrong_arguments_are_refused_with_a_reason() {
    let mut drawing = blank();
    let shape = plain(&mut drawing, &square(0.0, 0.0, 10.0));
    let mut add = |figure: Figure, spot: Spot| {
        add_shape(&mut drawing, &figure, &Look::default(), &Details::default(), spot).expect_err("it's refused")
    };
    let nowhere = Spot::default();
    assert_eq!(add(Figure::Path { data: "M0 0 L oops".to_owned() }, nowhere), Refusal::BadPath);
    assert_eq!(add(Figure::Path { data: String::new() }, nowhere), Refusal::BadPath);
    assert!(matches!(add(square(f64::NAN, 0.0, 5.0), nowhere), Refusal::BadNumber(_)));
    assert!(matches!(add(square(0.0, 0.0, -5.0), nowhere), Refusal::BadNumber(_)));
    let hub = Point::ZERO;
    assert!(matches!(
        add(Figure::Polygon { center: hub, radius: 5.0, sides: 2, turn: 0.0 }, nowhere),
        Refusal::BadNumber(_)
    ));
    assert_eq!(add(square(0.0, 0.0, 5.0), Spot { parent: Some(shape), ..nowhere }), Refusal::NotAGroup(shape));
    let gone = Key(u64::MAX);
    assert_eq!(add(square(0.0, 0.0, 5.0), Spot { order: Order::Behind(gone), ..nowhere }), Refusal::Missing(gone));
    assert_eq!(delete(&mut drawing, &[gone]), Err(Refusal::Missing(gone)));
    assert!(matches!(group(&mut drawing, &[], &Details::default()), Err(Refusal::Unsuitable(_))));
    assert_eq!(set_path(&mut drawing, shape, "nonsense"), Err(Refusal::BadPath));
    assert!(matches!(set_opacity(&mut drawing, &[shape], 4.0), Err(Refusal::BadNumber(_))));
    assert!(matches!(set_id(&mut drawing, shape, "two words"), Err(Refusal::BadId(_))));
    assert!(matches!(ungroup(&mut drawing, shape), Err(Refusal::NotAGroup(_))));
    assert!(matches!(release(&mut drawing, shape), Err(Refusal::Unsuitable(_))));
    let junk = import(&mut drawing, "<p/>", nowhere, &Landing::AsWritten(Vec2::ZERO), None);
    assert!(matches!(junk, Err(Refusal::BadDrawing(_))));
    assert!(transform(&mut drawing, &[shape], Affine::scale(0.0), false).is_err());
    assert_eq!(outline(&mut drawing).len(), 1);
}

#[test]
fn shapes_keep_their_kind_as_they_move_and_stretch() {
    let mut drawing = blank();
    let circle = plain(&mut drawing, &Figure::Ellipse { center: Point::new(50.0, 50.0), radii: Vec2::new(20.0, 20.0) });
    fit(&mut drawing, &[circle], Rect::new(0.0, 0.0, 80.0, 40.0)).expect("it stretches");
    let text = drawing.document().write();
    assert!(text.contains(r#"<ellipse cx="40" cy="20" rx="40" ry="20"/>"#), "{text}");
    let star = Figure::Star { center: Point::new(200.0, 100.0), radius: 40.0, tips: 5, inner: 0.5, turn: 0.0 };
    let star = plain(&mut drawing, &star);
    flip(&mut drawing, &[star], true).expect("it flips");
    assert_eq!(points_of(&drawing, star).expect("it has points").anchors().len(), 10);
    let before = around(&mut drawing, star);
    rotate(&mut drawing, &[star], 90.0, None).expect("it turns");
    assert!((around(&mut drawing, star).center() - before.center()).hypot() < 4.0);
    convert_to_path(&mut drawing, circle).expect("it converts");
    let data = points_of(&drawing, circle).expect("it has points").write();
    assert!(data.contains('A') && close(around(&mut drawing, circle), Rect::new(0.0, 0.0, 80.0, 40.0)));
}

#[test]
fn grouping_moving_between_groups_and_ungrouping_leave_things_where_they_were() {
    let mut drawing = blank();
    let shapes: Vec<Key> =
        (0..3).map(|index| plain(&mut drawing, &square(f64::from(index) * 30.0, 10.0, 20.0))).collect();
    let inner = group(&mut drawing, &shapes[..2], &Details::default()).expect("they group");
    rotate(&mut drawing, &[inner], 30.0, None).expect("it turns");
    let outer = group(&mut drawing, &[inner, shapes[2]], &Details::default()).expect("groups nest");
    fit(&mut drawing, &[outer], Rect::new(100.0, 100.0, 300.0, 200.0)).expect("it stretches");
    set_opacity(&mut drawing, &[inner], 0.5).expect("it fades");
    let places: Vec<Rect> = shapes.iter().map(|shape| around(&mut drawing, *shape)).collect();
    move_to(&mut drawing, &[shapes[2]], Spot { parent: Some(inner), order: Order::At(0) }).expect("it moves in");
    assert_eq!(drawing.scene().parent(shapes[2]), Some(inner));
    let within: Vec<Key> = drawing.scene().within(inner).iter().skip(1).map(|item| item.key).collect();
    assert_eq!(within, [shapes[2], shapes[0], shapes[1]]);
    assert!(move_to(&mut drawing, &[outer], Spot { parent: Some(inner), order: Order::Front }).is_err());
    assert_eq!(ungroup(&mut drawing, outer), Ok(vec![inner]));
    assert_eq!(ungroup(&mut drawing, inner).expect("it comes apart").len(), 3);
    for (shape, place) in shapes.iter().zip(places) {
        assert!(close(around(&mut drawing, *shape), place), "{shape:?}");
        assert_eq!(drawing.scene().parent(*shape), None);
    }
}

#[test]
fn order_can_be_changed_by_steps_and_by_place() {
    let mut drawing = blank();
    let shapes: Vec<Key> = (0..4).map(|index| plain(&mut drawing, &square(f64::from(index), 0.0, 5.0))).collect();
    let mut order = |step: Step, keys: &[usize]| {
        let keys: Vec<Key> = keys.iter().map(|index| shapes[*index]).collect();
        reorder(&mut drawing, &keys, step).expect("it's reordered");
        let now = drawing.scene();
        let place = |item: &crate::scene::Item| shapes.iter().position(|shape| *shape == item.key).expect("it's known");
        now.items.iter().map(place).collect::<Vec<_>>()
    };
    assert_eq!(order(Step::ToFront, &[0, 1]), [2, 3, 0, 1]);
    assert_eq!(order(Step::Backward, &[0, 1]), [2, 0, 1, 3]);
    assert_eq!(order(Step::Forward, &[0, 1]), [2, 3, 0, 1]);
    assert_eq!(order(Step::ToBack, &[0, 1]), [0, 1, 2, 3]);
    assert_eq!(order(Step::ToBack, &[0]), [0, 1, 2, 3]);
}

#[test]
fn paint_gradients_and_outlines_are_set_and_read_back() {
    let mut drawing = blank();
    let one = plain(&mut drawing, &square(0.0, 0.0, 50.0));
    let gradient = Coat::Gradient(Gradient::linear(RED, Ink { alpha: 0.5, ..Ink::WHITE }));
    coat(&mut drawing, &[one], Channel::Fill, &gradient).expect("it's painted");
    assert_eq!(coat_of(&drawing, one, Channel::Fill), Ok(gradient.clone()));
    let copies = duplicate(&mut drawing, &[one], Vec2::new(60.0, 0.0)).expect("it's copied");
    let Coat::Gradient(shape) = &gradient else { return };
    let round = Coat::Gradient(shape.switched(true));
    coat(&mut drawing, &copies, Channel::Fill, &round).expect("it's painted");
    assert_eq!(
        coat_of(&drawing, one, Channel::Fill),
        Ok(gradient),
        "a gradient two things share is only changed for one"
    );
    assert_eq!(coat_of(&drawing, copies[0], Channel::Fill), Ok(round));
    coat(&mut drawing, &copies, Channel::Fill, &Coat::Bare).expect("it's painted");
    assert_eq!(drawing.document().write().matches("Gradient id=").count(), 1, "what nothing uses is dropped");
    coat(&mut drawing, &copies, Channel::Stroke, &Coat::Solid(Ink { alpha: 0.25, ..RED })).expect("it's painted");
    set_stroke_width(&mut drawing, &copies, 4.0).expect("it's set");
    set_dashes(&mut drawing, &copies, &[4.0, 2.0]).expect("it's set");
    set_cap(&mut drawing, &copies, Cap::Round).expect("it's set");
    set_join(&mut drawing, &copies, Join::Bevel).expect("it's set");
    let text = drawing.document().write();
    for part in ["stroke-opacity=\"0.25\"", "stroke-width=\"4\"", "stroke-dasharray=\"4 2\"", "\"round\"", "\"bevel\""]
    {
        assert!(text.contains(part), "{part} in {text}");
    }
}

#[test]
fn a_mask_goes_on_and_comes_off_again() {
    for through in [Through::Light, Through::Outline] {
        let mut drawing = blank();
        let covered = plain(&mut drawing, &square(0.0, 0.0, 100.0));
        let hole = plain(&mut drawing, &Figure::Ellipse { center: (50.0, 50.0).into(), radii: (30.0, 30.0).into() });
        let before = outline(&mut drawing);
        let holder = mask(&mut drawing, &[covered], hole, through).expect("it's masked");
        assert_eq!(outline(&mut drawing).len(), 2, "the mask itself is no longer drawn");
        assert!(drawing.document().write().contains(if through == Through::Light {
            "mask=\"url(#mask1)\""
        } else {
            "clip-path=\"url(#clip1)\""
        }));
        assert!(matches!(ungroup(&mut drawing, holder), Err(Refusal::Unsuitable(_))));
        move_by(&mut drawing, &[holder], Vec2::new(10.0, 0.0)).expect("it moves with its mask");
        move_by(&mut drawing, &[holder], Vec2::new(-10.0, 0.0)).expect("and back");
        assert_eq!(release(&mut drawing, holder).expect("it's let go").len(), 2);
        let after = outline(&mut drawing);
        let looks = |entries: &[crate::operate::outline::Entry]| -> Vec<_> {
            entries.iter().map(|entry| (entry.kind, entry.bounds, entry.parent)).collect()
        };
        assert_eq!(looks(&before), looks(&after));
        assert!(mask(&mut drawing, &[covered], covered, through).is_err());
    }
}

#[test]
fn details_ids_and_visibility() {
    let text = r##"<svg xmlns="http://www.w3.org/2000/svg"><rect id="old" width="5" height="5"/><use href="#old"/><g style="fill:url(#old)"/></svg>"##;
    let mut drawing = drawing(text);
    let shape = drawing.scene().items[0].key;
    set_id(&mut drawing, shape, "new").expect("it's changed");
    let text = drawing.document().write();
    assert!(!text.contains("old") && text.contains("href=\"#new\"") && text.contains("url(#new)"), "{text}");
    rename(&mut drawing, shape, "Door").expect("it's named");
    describe(&mut drawing, shape, "Shut").expect("it's described");
    set_hidden(&mut drawing, &[shape], true).expect("it's hidden");
    let entry = outline(&mut drawing).remove(0);
    assert_eq!((entry.name.as_deref(), entry.description.as_deref(), entry.hidden), (Some("Door"), Some("Shut"), true));
    set_hidden(&mut drawing, &[shape], false).expect("it's shown");
    rename(&mut drawing, shape, "").expect("its name goes");
    let entry = outline(&mut drawing).remove(0);
    assert_eq!((entry.name, entry.hidden), (None, false));
}

#[test]
fn lining_up_the_page_and_passing_parts_between_drawings() {
    let mut drawing = blank();
    let one = plain(&mut drawing, &square(10.0, 10.0, 20.0));
    let two = plain(&mut drawing, &square(50.0, 80.0, 40.0));
    align(&mut drawing, &[one, two], Side::Right).expect("they line up");
    assert_eq!(around(&mut drawing, one).x1, 90.0);
    align(&mut drawing, &[one], Side::Middle).expect("one lines up with the page");
    assert_eq!(around(&mut drawing, one).center().y, 150.0);
    set_page(&mut drawing, 640.0, 480.0).expect("the page grows");
    assert_eq!(drawing.document().page(), Rect::new(0.0, 0.0, 640.0, 480.0));

    let part = export(&mut drawing, &[two]).expect("it's written");
    let mut other = blank();
    let holder = {
        let shape = plain(&mut other, &square(0.0, 0.0, 9.0));
        group(&mut other, &[shape], &Details::default()).expect("it groups")
    };
    transform(&mut other, &[holder], Affine::scale(2.0), true).expect("it grows");
    let spot = Spot { parent: Some(holder), ..Spot::default() };
    let landing = Landing::AsWritten(Vec2::new(5.0, 0.0));
    let made = import(&mut other, &part, spot, &landing, None).expect("it comes in");
    assert_eq!(other.scene().parent(made[0]), Some(holder));
    assert!(close(around(&mut other, made[0]), Rect::new(55.0, 80.0, 95.0, 120.0)), "where it was, and five across");
}
