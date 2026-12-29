//! How the focus moves within a set of elements, and leaves it.

use std::sync::Arc;

use crate::event::Direction;
use crate::geometry::Axis;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flow {
    List(Axis),
    Free,
}

/// What going on past the last one does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AtEdge {
    Leave,
    Stop,
    Wrap,
    To(Arc<str>),
}

impl AtEdge {
    pub fn to(key: &str) -> AtEdge {
        AtEdge::To(key.into())
    }
}

/// Which one has the focus as it comes in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entry {
    Last,
    First,
    Nearest,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub flow: Flow,
    pub entry: Entry,
    edges: [AtEdge; 4],
}

impl Group {
    /// Goes from one to the next in order, along `axis`.
    pub fn list(axis: Axis) -> Group {
        Group { flow: Flow::List(axis), entry: Entry::Last, edges: [const { AtEdge::Leave }; 4] }
    }

    /// Goes to whichever is nearest that way.
    pub fn free() -> Group {
        Group { flow: Flow::Free, entry: Entry::Last, edges: [const { AtEdge::Leave }; 4] }
    }

    pub fn edge(mut self, direction: Direction, edge: AtEdge) -> Group {
        self.edges[place(direction)] = edge;
        self
    }

    pub fn ends(mut self, axis: Axis, edge: AtEdge) -> Group {
        let [back, forward] = match axis {
            Axis::Vertical => [Direction::Up, Direction::Down],
            Axis::Horizontal => [Direction::Left, Direction::Right],
        };
        self.edges[place(back)] = edge.clone();
        self.edges[place(forward)] = edge;
        self
    }

    pub fn entry(mut self, entry: Entry) -> Group {
        self.entry = entry;
        self
    }

    pub fn at_edge(&self, direction: Direction) -> &AtEdge {
        &self.edges[place(direction)]
    }
}

fn place(direction: Direction) -> usize {
    match direction {
        Direction::Up => 0,
        Direction::Down => 1,
        Direction::Left => 2,
        Direction::Right => 3,
    }
}
