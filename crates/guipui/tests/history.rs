use std::time::Duration;

use guipui::history::{Change, History};

fn dragged() -> Change {
    Change::new("Drag").run("drag")
}

#[test]
fn it_goes_back_and_forward_and_says_what_it_takes_back() {
    let mut history = History::default();
    assert!(!history.can_undo() && history.undo(0).is_none() && !history.can_redo());
    history.record("Add", 0);
    history.record("Double", 1);
    assert_eq!((history.undo_label(), history.redo_label()), (Some("Double"), None));
    assert_eq!(history.undo(2), Some(1));
    assert_eq!((history.undo_label(), history.redo_label()), (Some("Add"), Some("Double")));
    assert_eq!(history.undo(1), Some(0));
    assert_eq!(history.redo(0), Some(1));
    assert_eq!(history.redo(1), Some(2));
    assert_eq!(history.undo(2), Some(1));
    history.record("Other", 1);
    assert_eq!((history.redo_label(), history.undo_label()), (None, Some("Other")));
}

#[test]
fn a_run_is_one_step_until_something_comes_between() {
    let mut history = History::default();
    for state in 0..5 {
        history.record(dragged(), state);
    }
    history.end_run();
    history.record(dragged(), 5);
    history.record(Change::new("Drag").run("another"), 6);
    assert_eq!(history.undo(7), Some(6));
    history.record(dragged(), 6);
    assert_eq!(history.undo(8), Some(6), "an undo ends a run");
    assert_eq!(history.undo(6), Some(5));
    assert_eq!(history.undo(5), Some(0));
    assert!(!history.can_undo());
}

#[test]
fn a_run_that_ended_goes_on_if_it_is_soon_enough() {
    let steps = |within: Duration| {
        let mut history = History::default().rejoins(within);
        for state in 0..3 {
            history.record(dragged(), state);
            history.end_run();
        }
        std::iter::from_fn(|| history.undo(9)).count()
    };
    assert_eq!((steps(Duration::ZERO), steps(Duration::from_secs(600))), (3, 1));
}

#[test]
fn the_oldest_go_when_there_are_too_many_or_they_weigh_too_much() {
    let left = |mut history: History<usize>, weights: &[usize]| {
        for (state, weight) in weights.iter().enumerate() {
            history.record(Change::new("Paint").weight(*weight), state);
        }
        let mut left: Vec<usize> = std::iter::from_fn(|| history.undo(99)).collect();
        left.reverse();
        left
    };
    assert_eq!(left(History::default().most_steps(2), &[0; 4]), [2, 3]);
    assert_eq!(left(History::default().most_weight(10), &[4, 4, 4, 1]), [1, 2, 3]);
    assert_eq!(left(History::default().most_weight(10), &[4, 50]), [1], "the last is kept whatever it weighs");
    assert_eq!(left(History::default().most_weight(10), &[usize::MAX, usize::MAX]), [1]);

    let mut history = History::default().most_weight(10);
    history.record("Paint", 0);
    (1..5).for_each(|state| history.record(dragged().weight(4), state));
    assert_eq!((history.undo(5), history.undo(1)), (Some(1), None), "a run weighs what all of it does");
}

#[test]
fn a_run_that_came_to_nothing_is_no_step() {
    let mut history = History::default();
    history.record("Add", 0);
    history.end_run_at(&0);
    assert_eq!(history.undo_label(), Some("Add"), "only a run can come to nothing");
    history.record(dragged(), 1);
    history.record(dragged(), 5);
    history.end_run_at(&1);
    assert_eq!(history.undo_label(), Some("Add"));
    history.record(dragged(), 1);
    history.end_run_at(&2);
    history.end_run_at(&1);
    assert_eq!((history.undo(2), history.undo(1)), (Some(1), Some(0)));
}

#[test]
fn steps_can_be_only_what_changed() {
    let mut cells = [1, 2, 3];
    let mut history = History::default();
    let mut set = |history: &mut History<(usize, i32)>, place: usize, to: i32| {
        history.record("Edit", (place, std::mem::replace(&mut cells[place], to)));
        cells
    };
    set(&mut history, 0, 10);
    let mut cells = set(&mut history, 2, 30);
    let mut swap = |(place, value): (usize, i32)| (place, std::mem::replace(&mut cells[place], value));
    assert!(history.undo_with(&mut swap) && history.undo_with(&mut swap) && !history.undo_with(&mut swap));
    assert!(history.redo_with(&mut swap));
    assert_eq!(cells, [10, 2, 3]);
}
