//! The sizes of a grid's rows or columns.

use std::sync::Arc;

/// How big each row or column of a `grid` is.
#[derive(Clone, Debug, PartialEq)]
pub enum Tracks {
    Uniform { count: usize, extent: f32 },
    Sized(Arc<[f64]>),
}

impl Tracks {
    pub fn uniform(count: usize, extent: f32) -> Tracks {
        Tracks::Uniform { count, extent }
    }

    /// Each with a size of its own.
    pub fn sized(extents: impl IntoIterator<Item = f32>) -> Tracks {
        let mut end = 0.0;
        let ends = extents.into_iter().map(|extent| {
            end += f64::from(extent.max(0.0));
            end
        });
        Tracks::Sized(ends.collect())
    }

    pub fn count(&self) -> usize {
        match self {
            Tracks::Uniform { count, .. } => *count,
            Tracks::Sized(ends) => ends.len(),
        }
    }

    /// How far along one starts.
    pub fn start(&self, index: usize) -> f64 {
        match self {
            Tracks::Uniform { count, extent } => index.min(*count) as f64 * f64::from(*extent),
            Tracks::Sized(ends) => match index.min(ends.len()) {
                0 => 0.0,
                index => ends[index - 1],
            },
        }
    }

    pub fn extent(&self, index: usize) -> f32 {
        (self.start(index + 1) - self.start(index)) as f32
    }

    pub fn total(&self) -> f64 {
        self.start(self.count())
    }

    /// Which one is this far along.
    pub fn at(&self, position: f64) -> usize {
        match self {
            Tracks::Uniform { count, extent } if *extent > 0.0 => {
                ((position.max(0.0) / f64::from(*extent)).floor() as usize).min(*count)
            }
            Tracks::Uniform { count, .. } => *count,
            Tracks::Sized(ends) => ends.partition_point(|end| *end <= position),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Tracks;

    #[test]
    fn sized_tracks_are_found_by_position() {
        let tracks = Tracks::sized([10.0, 30.0, 20.0]);
        assert_eq!((tracks.count(), tracks.total()), (3, 60.0));
        assert_eq!((tracks.start(1), tracks.extent(1)), (10.0, 30.0));
        assert_eq!(
            [tracks.at(0.0), tracks.at(9.9), tracks.at(10.0), tracks.at(59.0), tracks.at(60.0)],
            [0, 0, 1, 2, 3]
        );
    }

    #[test]
    fn uniform_tracks_are_found_by_position() {
        let tracks = Tracks::uniform(4, 25.0);
        assert_eq!((tracks.start(2), tracks.extent(3), tracks.total()), (50.0, 25.0, 100.0));
        assert_eq!([tracks.at(0.0), tracks.at(49.0), tracks.at(50.0), tracks.at(500.0)], [0, 1, 2, 4]);
    }
}
