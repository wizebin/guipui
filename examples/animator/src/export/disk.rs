use std::fs::File;
use std::io::{BufWriter, Error, Write};
use std::path::Path;

use crate::export::gif::Maker;
use crate::export::{Kind, Order, Stopped, Watch, exported_size, video};
use crate::unfinished::Unfinished;

fn failed(error: Error) -> Stopped {
    Stopped::Failed(error.to_string())
}

pub fn export(order: &Order, watch: &Watch) -> Result<(), Stopped> {
    let path = order.file.path().ok_or_else(|| Stopped::Failed("It has nowhere to go.".to_owned()))?;
    let unfinished = Unfinished::new(path).map_err(failed)?;
    write(order, unfinished.path(), watch)?;
    watch.reached(1, 1)?;
    unfinished.keep().map_err(failed)
}

fn write(order: &Order, path: &Path, watch: &Watch) -> Result<(), Stopped> {
    match order.kind {
        Kind::Gif => {
            let file = BufWriter::new(File::create(path).map_err(failed)?);
            let mut maker = Maker::new(order.document.clone(), order.percent, file)?;
            while maker.step(watch)? {}
            maker.finish()?.flush().map_err(failed)
        }
        Kind::Mp4 | Kind::Mov => {
            let (width, height) = exported_size(&order.document, order.kind, order.percent);
            let shape = video::Shape { width, height, rate: order.document.rate };
            let encoder = video::open(order.kind, path, shape)?;
            video::write(&order.document, order.percent, shape, encoder, watch)
        }
    }
}
