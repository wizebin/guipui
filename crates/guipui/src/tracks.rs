//! The sizes of a grid's rows or columns.

use std::sync::Arc;

/// How big each row or column of a `grid` is.
#[derive(Clone, Debug, PartialEq)]
pub enum Tracks {
    Uniform { count: usize, extent: f32 },
    Sized(Arc<[f64]>),
    Led { ends: Arc<[f64]>, count: usize, extent: f32 },
}

impl Tracks {
    pub fn uniform(count: usize, extent: f32) -> Tracks {
        Tracks::Uniform { count, extent }
    }

    /// Each with a size of its own.
    pub fn sized(extents: impl IntoIterator<Item = f32>) -> Tracks {
        Tracks::Sized(ends(extents))
    }

    /// The first few with sizes of their own, as for headings, and any number after them that are all one size.
    pub fn led(first: impl IntoIterator<Item = f32>, count: usize, extent: f32) -> Tracks {
        Tracks::Led { ends: ends(first), count, extent }
    }

    pub fn count(&self) -> usize {
        match self {
            Tracks::Uniform { count, .. } => *count,
            Tracks::Sized(ends) => ends.len(),
            Tracks::Led { ends, count, .. } => ends.len() + count,
        }
    }

    /// How far along one starts.
    pub fn start(&self, index: usize) -> f64 {
        match self {
            Tracks::Uniform { count, extent } => index.min(*count) as f64 * f64::from(*extent),
            Tracks::Sized(ends) => start_in(ends, index),
            Tracks::Led { ends, count, extent } => {
                start_in(ends, index) + index.saturating_sub(ends.len()).min(*count) as f64 * f64::from(*extent)
            }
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
            Tracks::Led { ends, count, extent } => match ends.partition_point(|end| *end <= position) {
                first if first < ends.len() => first,
                first => first + Tracks::uniform(*count, *extent).at(position - start_in(ends, first)),
            },
        }
    }
}

fn ends(extents: impl IntoIterator<Item = f32>) -> Arc<[f64]> {
    let mut end = 0.0;
    let ends = extents.into_iter().map(|extent| {
        end += f64::from(extent.max(0.0));
        end
    });
    ends.collect()
}

fn start_in(ends: &[f64], index: usize) -> f64 {
    index.min(ends.len()).checked_sub(1).map_or(0.0, |before| ends[before])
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
    fn the_first_few_can_have_sizes_of_their_own() {
        let tracks = Tracks::led([32.0, 34.0], 1000, 20.0);
        assert_eq!((tracks.count(), tracks.total()), (1002, 20_066.0));
        assert_eq!([0, 1, 2, 3, 1002, 5000].map(|at| tracks.start(at)), [0.0, 32.0, 66.0, 86.0, 20_066.0, 20_066.0]);
        assert_eq!([tracks.extent(1), tracks.extent(2)], [34.0, 20.0]);
        assert_eq!([31.0, 32.0, 65.0, 66.0, 86.0, 30_000.0].map(|at| tracks.at(at)), [0, 1, 1, 2, 3, 1002]);
    }

    #[test]
    fn uniform_tracks_are_found_by_position() {
        let tracks = Tracks::uniform(4, 25.0);
        assert_eq!((tracks.start(2), tracks.extent(3), tracks.total()), (50.0, 25.0, 100.0));
        assert_eq!([tracks.at(0.0), tracks.at(49.0), tracks.at(50.0), tracks.at(500.0)], [0, 1, 2, 4]);
    }
}
