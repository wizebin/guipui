//! Clips from files.

use std::fmt;
#[cfg(feature = "ogg")]
use std::io::Cursor;

#[cfg(feature = "ogg")]
use lewton::{inside_ogg::OggStreamReader, samples::InterleavedSamples};

use crate::Clip;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unreadable {
    /// Neither a WAV nor an OGG.
    Unknown,
    /// An OGG, for which there's the feature `ogg`.
    NoOgg,
    /// A kind of WAV whose samples aren't plain numbers, by its number.
    Packed(u16),
    Broken(String),
}

impl fmt::Display for Unreadable {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Unreadable::Unknown => formatter.write_str("it's neither a WAV nor an OGG"),
            Unreadable::NoOgg => formatter.write_str("it's an OGG, which takes the feature `ogg` of guipui-sound"),
            Unreadable::Packed(kind) => write!(formatter, "it's a WAV of kind {kind}, and only plain samples are read"),
            Unreadable::Broken(why) => write!(formatter, "it's broken: {why}"),
        }
    }
}

impl std::error::Error for Unreadable {}

fn broken(why: impl ToString) -> Unreadable {
    Unreadable::Broken(why.to_string())
}

pub fn read(bytes: &[u8]) -> Result<Clip, Unreadable> {
    match bytes {
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'A', b'V', b'E', chunks @ ..] => wav(chunks),
        [b'O', b'g', b'g', b'S', ..] => ogg(bytes),
        _ => Err(Unreadable::Unknown),
    }
}

/// The first two of however many channels there are.
fn clip(rate: u32, channels: usize, samples: impl Iterator<Item = f32>) -> Result<Clip, Unreadable> {
    if rate == 0 || channels == 0 {
        return Err(broken("it has no channels, or no samples a second"));
    }
    let heard = channels.min(2);
    let samples = samples.enumerate().filter(|(at, _)| at % channels < heard).map(|(_, sample)| sample);
    let mut samples: Vec<f32> = samples.collect();
    // A file that was cut may end with a left and no right.
    samples.truncate(samples.len() / heard * heard);
    Ok(Clip { samples: samples.into(), rate, channels: heard })
}

const PLAIN: u16 = 1;
const FLOATS: u16 = 3;
/// Says what it is further on.
const EXTENDED: u16 = 0xFFFE;

fn wav(mut rest: &[u8]) -> Result<Clip, Unreadable> {
    let mut format = None;
    while let Some((&[one, two, three, four, size @ ..], after)) = rest.split_first_chunk::<8>() {
        // One that was written as it was recorded may say that it's longer than it is.
        let size = u32::from_le_bytes(size) as usize;
        let chunk = &after[..size.min(after.len())];
        match &[one, two, three, four] {
            b"fmt " => format = Some(chunk),
            b"data" => return samples(format.ok_or_else(|| broken("it doesn't say what it's made of"))?, chunk),
            _ => {}
        }
        rest = after.get(size.saturating_add(size % 2)..).unwrap_or_default();
    }
    Err(broken("there's no sound in it"))
}

fn samples(format: &[u8], data: &[u8]) -> Result<Clip, Unreadable> {
    let two = |at: usize| format.get(at..at + 2).map(|pair| u16::from_le_bytes([pair[0], pair[1]]));
    let (Some(kind), Some(channels), Some(low), Some(high), Some(bits)) = (two(0), two(2), two(4), two(6), two(14))
    else {
        return Err(broken("it doesn't say what it's made of"));
    };
    let kind = if kind == EXTENDED { two(24).unwrap_or(kind) } else { kind };
    let to_sample: fn(&[u8]) -> f32 = match (kind, bits) {
        (PLAIN, 8) => |bytes| (f32::from(bytes[0]) - 128.0) / 128.0,
        (PLAIN, 16) => |bytes| f32::from(i16::from_le_bytes([bytes[0], bytes[1]])) / 32_768.0,
        (PLAIN, 24) => |bytes| i32::from_le_bytes([0, bytes[0], bytes[1], bytes[2]]) as f32 / 2_147_483_648.0,
        (PLAIN, 32) => |bytes| i32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as f32 / 2_147_483_648.0,
        (FLOATS, 32) => |bytes| f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
        (PLAIN | FLOATS, _) => return Err(broken(format!("it has {bits} bits to a sample"))),
        _ => return Err(Unreadable::Packed(kind)),
    };
    let rate = u32::from(low) | u32::from(high) << 16;
    clip(rate, usize::from(channels), data.chunks_exact(usize::from(bits / 8)).map(to_sample))
}

#[cfg(not(feature = "ogg"))]
fn ogg(_bytes: &[u8]) -> Result<Clip, Unreadable> {
    Err(Unreadable::NoOgg)
}

#[cfg(feature = "ogg")]
fn ogg(bytes: &[u8]) -> Result<Clip, Unreadable> {
    let mut reader = OggStreamReader::new(Cursor::new(bytes)).map_err(broken)?;
    let (rate, channels) = (reader.ident_hdr.audio_sample_rate, usize::from(reader.ident_hdr.audio_channels));
    let mut samples = Vec::new();
    while let Some(packet) = reader.read_dec_packet_generic::<InterleavedSamples<f32>>().map_err(broken)? {
        samples.extend(packet.samples);
    }
    clip(rate, channels, samples.into_iter())
}

#[cfg(test)]
mod tests {
    use super::{Unreadable, read};
    use crate::{Clip, Manner, Sounds};

    fn chunk(name: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let padding = vec![0; data.len() % 2];
        [name.as_slice(), &(data.len() as u32).to_le_bytes(), data, &padding].concat()
    }

    fn wav(kind: u16, channels: u16, bits: u16, data: &[u8]) -> Vec<u8> {
        let each = channels * bits / 8;
        let halves = |number: u32| number.to_le_bytes();
        let format = [
            &kind.to_le_bytes()[..],
            &channels.to_le_bytes(),
            &halves(1000),
            &halves(1000 * u32::from(each)),
            &each.to_le_bytes(),
            &bits.to_le_bytes(),
        ]
        .concat();
        let chunks = [chunk(b"LIST", b"odd"), chunk(b"fmt ", &format), chunk(b"data", data)].concat();
        [b"RIFF".as_slice(), &(chunks.len() as u32 + 4).to_le_bytes(), b"WAVE", &chunks].concat()
    }

    fn heard(clip: &Clip) -> Vec<[f32; 2]> {
        let sounds = Sounds::unheard();
        sounds.play_as(clip, Manner { volume: 0.5, ..Manner::default() });
        sounds.take(1000, 3)[1..].to_vec()
    }

    #[test]
    fn every_plain_wav_is_read() {
        let quarter = 0.25f32.to_le_bytes();
        for (kind, bits, one) in
            [(1, 8, &[160][..]), (1, 16, &[0, 32]), (1, 24, &[0, 0, 32]), (1, 32, &[0, 0, 0, 32]), (3, 32, &quarter)]
        {
            let clip = read(&wav(kind, 1, bits, &one.repeat(100))).expect("it's a WAV");
            assert_eq!((heard(&clip), clip.seconds()), (vec![[0.125; 2]; 2], 0.1), "{bits}");
        }
    }

    #[test]
    fn left_and_right_stay_apart_and_more_are_left_out() {
        for channels in [2, 3] {
            let data = [[0, 32], [0, 224], [0, 64]][..channels].concat().repeat(50);
            let clip = read(&wav(1, channels as u16, 16, &data)).expect("it's a WAV");
            assert_eq!((heard(&clip), clip.seconds()), (vec![[0.125, -0.125]; 2], 0.05));
        }
    }

    #[test]
    fn what_cannot_be_read_says_why_and_a_cut_one_is_as_long_as_it_is() {
        assert_eq!(read(b"nothing at all").err(), Some(Unreadable::Unknown));
        assert_eq!(read(&wav(2, 1, 4, &[0; 8])).err(), Some(Unreadable::Packed(2)));
        assert!(matches!(read(&wav(1, 1, 12, &[0; 8])).err(), Some(Unreadable::Broken(_))));
        assert!(matches!(read(&wav(1, 0, 16, &[0; 8])).err(), Some(Unreadable::Broken(_))));
        let whole = wav(1, 1, 16, &[0; 200]);
        assert_eq!(read(&whole[..whole.len() - 100]).expect("it's a WAV").seconds(), 0.05);
        (0..whole.len()).for_each(|length| drop(read(&whole[..length])));
        assert_eq!(Clip::read(b"nothing at all").seconds(), 0.0);
    }

    #[test]
    fn a_cut_one_still_repeats_and_what_is_no_number_is_silent() {
        let whole = wav(1, 2, 16, &[0, 32].repeat(20));
        for cut in 1..4 {
            let sounds = Sounds::unheard();
            let clip = read(&whole[..whole.len() - cut]).expect("it's a WAV");
            sounds.play_as(&clip, Manner { repeats: true, ..Manner::default() });
            assert_eq!(sounds.take(1000, 500).last(), Some(&[0.25; 2]), "{cut}");
        }
        let odd = [f32::NAN, f32::INFINITY, 0.25, 0.0].map(f32::to_le_bytes).concat();
        let clip = read(&wav(3, 1, 32, &odd)).expect("it's a WAV");
        let sounds = Sounds::unheard();
        sounds.play(&clip);
        assert_eq!(sounds.take(1000, 4)[2], [0.25; 2]);
    }

    #[test]
    fn however_quick_it_is_it_goes_on() {
        for speed in [f32::INFINITY, 1e9, f32::NAN] {
            let sounds = Sounds::unheard();
            let clip = Clip::new(1000, [0.5; 10]);
            sounds.play_as(&clip, Manner { speed, repeats: true, ..Manner::default() });
            assert_eq!(sounds.take(1000, 100).len(), 100);
        }
    }

    #[cfg(feature = "ogg")]
    #[test]
    fn an_ogg_is_read() {
        let bytes = include_bytes!("../tests/tone.ogg");
        let clip = read(bytes).expect("it's an OGG");
        assert!((clip.seconds() - 0.25).abs() < 0.02, "{}", clip.seconds());
        let sounds = Sounds::unheard();
        sounds.play(&clip);
        let most = |side: usize, taken: &[[f32; 2]]| taken.iter().map(|pair| pair[side].abs()).fold(0.0, f32::max);
        let taken = sounds.take(44_100, 8000);
        assert!(most(0, &taken) > 0.2 && most(1, &taken) < 0.05, "{} {}", most(0, &taken), most(1, &taken));
        assert!(matches!(read(&bytes[..100]).err(), Some(Unreadable::Broken(_))));
    }
}
