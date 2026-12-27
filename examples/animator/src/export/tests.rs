use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::Arc;

use guipui::file::File;

use crate::document::Document;
use crate::export::disk::export;
use crate::export::video::{Shape, write};
use crate::export::yuv::nv12;
use crate::export::{Kind, Order, Stopped, Watch, exported_size, ffmpeg};
use crate::platform::KINDS;
use crate::raster::{Flat, Raster, ink};

const COLORS: [[u8; 3]; 4] = [[220, 40, 40], [30, 160, 70], [40, 70, 210], [240, 200, 40]];
const PAPER: [u8; 3] = [250, 240, 225];

fn stripes(width: u32, height: u32) -> Document {
    let mut document = Document::new(width, height, 12);
    document.paper = PAPER;
    for (index, color) in COLORS.into_iter().enumerate() {
        if index > 0 {
            document.add_frame(index);
        }
        let mut cell = Raster::new(width, height);
        let alpha = if index == 3 { 128 } else { 255 };
        for y in 0..height as i32 {
            for x in 0..width as i32 / 2 {
                cell.set_pixel(x, y, ink(color, alpha));
            }
        }
        document.set_cell(0, index, cell);
    }
    document.frames[1].hold = 3;
    document
}

fn names(folder: &Path) -> Vec<String> {
    fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect()
}

fn have(tool: &str) -> bool {
    Command::new(tool).arg("-version").output().is_ok_and(|output| output.status.success())
}

fn probe(path: &Path, entries: &str) -> String {
    let output = Command::new("ffprobe")
        .args(["-v", "error", "-count_frames", "-select_streams", "v:0", "-show_entries", entries])
        .args(["-of", "csv=p=0"])
        .arg(path)
        .output()
        .unwrap();
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

/// The option had another name before ffmpeg 5.1.
fn every_frame() -> &'static str {
    let help = Command::new("ffmpeg").args(["-v", "error", "-h", "full"]).output().unwrap().stdout;
    if String::from_utf8_lossy(&help).contains("-fps_mode") { "-fps_mode" } else { "-vsync" }
}

fn decoded(path: &Path) -> Vec<u8> {
    let output = Command::new("ffmpeg")
        .args(["-v", "error", "-nostdin", "-i"])
        .arg(path)
        .args([every_frame(), "passthrough", "-f", "rawvideo", "-pix_fmt", "rgba", "pipe:1"])
        .output()
        .unwrap();
    assert!(output.stderr.is_empty(), "{}", String::from_utf8_lossy(&output.stderr));
    output.stdout
}

fn near(found: &[u8], wanted: [u8; 3], slack: u8) -> bool {
    found.iter().zip(wanted).all(|(found, wanted)| found.abs_diff(wanted) <= slack)
}

fn order(document: Document, kind: Kind, path: &Path) -> Order {
    Order { document: Arc::new(document), kind, percent: 100, file: File::at(path) }
}

fn check_video(path: &Path, (width, height): (u32, u32)) {
    assert_eq!(
        probe(path, "stream=codec_name,width,height,r_frame_rate,nb_read_frames"),
        format!("h264,{width},{height},12/1,6")
    );
    let seconds: f64 = probe(path, "format=duration").parse().unwrap();
    assert!((seconds - 0.5).abs() < 0.01, "{seconds} seconds");
    let frames = decoded(path);
    let size = (width * height * 4) as usize;
    assert_eq!(frames.len(), size * 6);
    let mixed = std::array::from_fn(|channel| COLORS[3][channel] / 2 + PAPER[channel] / 2);
    let shown = [COLORS[0], COLORS[1], COLORS[1], COLORS[1], COLORS[2], mixed];
    for (frame, color) in frames.chunks_exact(size).zip(shown) {
        let pixel = |x: u32, y: u32| &frame[((y * width + x) * 4) as usize..][..3];
        assert!(near(pixel(width / 4, height / 2), color, 6), "{:?} for {color:?}", pixel(width / 4, height / 2));
        assert!(near(pixel(width - 1, height - 1), PAPER, 6), "{:?} for paper", pixel(width - 1, height - 1));
    }
}

#[test]
fn videos_decode_as_they_were_drawn() {
    if !have("ffmpeg") || !have("ffprobe") {
        return;
    }
    let folder = tempfile::tempdir().unwrap();
    for kind in [Kind::Mp4, Kind::Mov] {
        for (width, height) in [(320, 180), (321, 181), (1920, 1080)] {
            let path = folder.path().join(format!("{width}.{}", kind.extension()));
            export(&order(stripes(width, height), kind, &path), &Watch::default()).unwrap();
            check_video(&path, (width.next_multiple_of(2), height.next_multiple_of(2)));
            let brand = fs::read(&path).unwrap()[8..12].to_vec();
            assert_eq!(brand == b"qt  ", kind == Kind::Mov);
        }
    }
    assert_eq!(names(folder.path()).len(), 6, "{:?}", names(folder.path()));
}

#[test]
fn an_installed_ffmpeg_gives_the_same_video() {
    if !have("ffmpeg") || !have("ffprobe") {
        return;
    }
    let folder = tempfile::tempdir().unwrap();
    for kind in [Kind::Mp4, Kind::Mov] {
        let path = folder.path().join(format!("a.{}", kind.extension()));
        let document = stripes(321, 181);
        let (width, height) = exported_size(&document, kind, 100);
        let shape = Shape { width, height, rate: 12 };
        write(&document, 100, shape, ffmpeg::open(kind, &path, shape).unwrap(), &Watch::default()).unwrap();
        check_video(&path, (322, 182));
    }
}

fn read_gif(path: &Path) -> (u16, u16, Vec<(u16, Vec<u8>)>) {
    let mut options = gif::DecodeOptions::new();
    options.set_color_output(gif::ColorOutput::RGBA);
    let mut decoder = options.read_info(fs::File::open(path).unwrap()).unwrap();
    let mut frames = Vec::new();
    while let Some(frame) = decoder.read_next_frame().unwrap() {
        frames.push((frame.delay, frame.buffer.to_vec()));
    }
    (decoder.width(), decoder.height(), frames)
}

#[test]
fn gifs_keep_exact_colours_and_time() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("a.gif");
    export(&order(stripes(33, 21), Kind::Gif, &path), &Watch::default()).unwrap();
    let (width, height, frames) = read_gif(&path);
    assert_eq!((width, height, frames.len()), (33, 21, 4));
    assert_eq!(frames.iter().map(|(delay, _)| *delay).collect::<Vec<_>>(), [8, 25, 9, 8]);
    for ((_, pixels), color) in frames.iter().zip(&COLORS[..3]) {
        assert_eq!(pixels[..3], *color);
        assert_eq!(pixels[32 * 4..33 * 4], [250, 240, 225, 255]);
    }
    if have("ffprobe") {
        assert_eq!(probe(&path, "stream=codec_name,width,height,nb_read_frames"), "gif,33,21,4");
        assert_eq!(decoded(&path).len(), 33 * 21 * 4 * 4);
    }
}

#[test]
fn a_gif_on_see_through_paper_clears_between_frames() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("a.gif");
    let mut document = stripes(40, 20);
    document.transparent = true;
    document.set_cell(0, 2, Raster::new(40, 20));
    export(&order(document, Kind::Gif, &path), &Watch::default()).unwrap();
    let (_, _, frames) = read_gif(&path);
    assert_eq!(frames[0].1[..4], [220, 40, 40, 255]);
    assert_eq!(frames[0].1[39 * 4 + 3], 0);
    if have("ffmpeg") {
        let shown = decoded(&path);
        let blank = &shown[40 * 20 * 4 * 2..][..40 * 20 * 4];
        assert!(blank.as_chunks::<4>().0.iter().all(|pixel| pixel[3] == 0), "the frame before shows through");
    }
}

#[test]
fn a_smaller_export_is_the_size_it_says() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("a.gif");
    let order = Order { percent: 25, ..order(stripes(202, 101), Kind::Gif, &path) };
    export(&order, &Watch::default()).unwrap();
    let (width, height, _) = read_gif(&path);
    assert_eq!((u32::from(width), u32::from(height)), exported_size(&order.document, Kind::Gif, 25));
    assert_eq!((width, height), (50, 25));
}

#[test]
fn a_cancelled_or_failed_export_leaves_what_was_there() {
    let folder = tempfile::tempdir().unwrap();
    let can = |kind: &Kind| *kind == Kind::Gif || cfg!(target_os = "macos") || have("ffmpeg");
    let kinds: Vec<Kind> = KINDS.iter().copied().filter(can).collect();
    for kind in kinds.iter().copied() {
        let path = folder.path().join(format!("a.{}", kind.extension()));
        fs::write(&path, "mine").unwrap();
        let watch = Watch::default();
        watch.cancel();
        assert_eq!(export(&order(stripes(64, 64), kind, &path), &watch), Err(Stopped::Cancelled));
        assert_eq!(fs::read(&path).unwrap(), b"mine");
        let nowhere = folder.path().join("missing").join("a.gif");
        assert!(matches!(export(&order(stripes(64, 64), kind, &nowhere), &Watch::default()), Err(Stopped::Failed(_))));
    }
    assert_eq!(names(folder.path()).len(), kinds.len(), "{:?}", names(folder.path()));
}

#[test]
fn an_export_stopped_part_way_leaves_nothing() {
    if !cfg!(target_os = "macos") {
        return;
    }
    let folder = tempfile::tempdir().unwrap();
    let mut document = stripes(640, 360);
    document.frames[2].hold = 240;
    let order = order(document, Kind::Mp4, &folder.path().join("a.mp4"));
    let watch = Arc::new(Watch::default());
    let watched = watch.clone();
    let running = std::thread::spawn(move || export(&order, &watched));
    while watch.progress() < 0.1 && !running.is_finished() {
        std::thread::yield_now();
    }
    watch.cancel();
    assert_eq!(running.join().unwrap(), Err(Stopped::Cancelled));
    assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 0);
}

#[test]
fn video_colours_are_worked_out_for_windows_as_bt_709_has_them() {
    let block = |color: [u8; 3]| nv12(&Flat::new(2, 2, [color[0], color[1], color[2], 255]));
    assert_eq!(block([255, 255, 255]), [235, 235, 235, 235, 128, 128]);
    assert_eq!(block([0, 0, 0]), [16, 16, 16, 16, 128, 128]);
    assert_eq!(block([255, 0, 0]), [63, 63, 63, 63, 102, 240]);
    assert_eq!(block([0, 0, 255]), [32, 32, 32, 32, 240, 118]);
}
