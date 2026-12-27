use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::ptr::null_mut;
use std::slice;

use windows::Win32::Media::MediaFoundation::{
    IMFAttributes, IMFMediaType, IMFSinkWriter, MF_MT_AVG_BITRATE, MF_MT_FRAME_RATE, MF_MT_FRAME_SIZE,
    MF_MT_INTERLACE_MODE, MF_MT_MAJOR_TYPE, MF_MT_PIXEL_ASPECT_RATIO, MF_MT_SUBTYPE, MF_MT_TRANSFER_FUNCTION,
    MF_MT_VIDEO_NOMINAL_RANGE, MF_MT_VIDEO_PRIMARIES, MF_MT_YUV_MATRIX, MF_TRANSCODE_CONTAINERTYPE, MF_VERSION,
    MFCreateAttributes, MFCreateMediaType, MFCreateMemoryBuffer, MFCreateSample, MFCreateSinkWriterFromURL,
    MFMediaType_Video, MFNominalRange_16_235, MFSTARTUP_FULL, MFShutdown, MFStartup, MFTranscodeContainerType_MPEG4,
    MFVideoFormat_H264, MFVideoFormat_NV12, MFVideoInterlace_Progressive, MFVideoPrimaries_BT709, MFVideoTransFunc_709,
    MFVideoTransferMatrix_BT709,
};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
use windows::core::{Error, GUID, PCWSTR, Result as Outcome};

use crate::export::video::{Encoder, Shape};
use crate::export::yuv::nv12;
use crate::raster::Flat;

const SECOND: i64 = 10_000_000;

struct Started;

impl Started {
    fn new() -> Outcome<Started> {
        // SAFETY: each is undone once when this is dropped, on the same thread.
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
            let started = Started;
            MFStartup(MF_VERSION, MFSTARTUP_FULL)?;
            Ok(started)
        }
    }
}

impl Drop for Started {
    fn drop(&mut self) {
        // SAFETY: balances `new`. Shutting down what never started does nothing but fail.
        unsafe {
            MFShutdown().ok();
            CoUninitialize();
        }
    }
}

struct Writer {
    writer: IMFSinkWriter,
    stream: u32,
    shape: Shape,
    pushed: i64,
    /// Last, so it's dropped after the writer.
    _started: Started,
}

fn said(error: Error) -> String {
    error.message()
}

fn pair(first: u32, second: u32) -> u64 {
    u64::from(first) << 32 | u64::from(second)
}

fn media_type(shape: Shape, coding: &GUID) -> Outcome<IMFMediaType> {
    // SAFETY: every attribute is set with the kind of value it's documented to hold.
    unsafe {
        let made = MFCreateMediaType()?;
        made.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        made.SetGUID(&MF_MT_SUBTYPE, coding)?;
        made.SetUINT64(&MF_MT_FRAME_SIZE, pair(shape.width, shape.height))?;
        made.SetUINT64(&MF_MT_FRAME_RATE, pair(u32::from(shape.rate), 1))?;
        made.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pair(1, 1))?;
        made.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
        made.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32)?;
        made.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32)?;
        made.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32)?;
        made.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32)?;
        Ok(made)
    }
}

fn start(path: &Path, shape: Shape) -> Outcome<Writer> {
    let started = Started::new()?;
    let name: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: `name` ends with a zero and outlives the call that reads it.
    unsafe {
        let mut attributes: Option<IMFAttributes> = None;
        MFCreateAttributes(&mut attributes, 1)?;
        if let Some(attributes) = &attributes {
            attributes.SetGUID(&MF_TRANSCODE_CONTAINERTYPE, &MFTranscodeContainerType_MPEG4)?;
        }
        let writer = MFCreateSinkWriterFromURL(PCWSTR(name.as_ptr()), None, attributes.as_ref())?;
        let coded = media_type(shape, &MFVideoFormat_H264)?;
        coded.SetUINT32(&MF_MT_AVG_BITRATE, shape.bit_rate())?;
        let stream = writer.AddStream(&coded)?;
        writer.SetInputMediaType(stream, &media_type(shape, &MFVideoFormat_NV12)?, None)?;
        writer.BeginWriting()?;
        Ok(Writer { writer, stream, shape, pushed: 0, _started: started })
    }
}

pub fn open(path: &Path, shape: Shape) -> Result<Box<dyn Encoder>, String> {
    start(path, shape).map(|writer| Box::new(writer) as Box<dyn Encoder>).map_err(said)
}

impl Writer {
    fn time(&self, tick: i64) -> i64 {
        tick * SECOND / i64::from(self.shape.rate)
    }

    fn send(&mut self, frame: &Flat) -> Outcome<()> {
        let bytes = nv12(frame);
        // SAFETY: the bytes are copied between locking and unlocking, into a buffer made to hold them.
        unsafe {
            let buffer = MFCreateMemoryBuffer(bytes.len() as u32)?;
            let mut place = null_mut();
            buffer.Lock(&mut place, None, None)?;
            slice::from_raw_parts_mut(place, bytes.len()).copy_from_slice(&bytes);
            buffer.Unlock()?;
            buffer.SetCurrentLength(bytes.len() as u32)?;
            let sample = MFCreateSample()?;
            sample.AddBuffer(&buffer)?;
            let (from, to) = (self.time(self.pushed), self.time(self.pushed + 1));
            sample.SetSampleTime(from)?;
            sample.SetSampleDuration(to - from)?;
            self.pushed += 1;
            self.writer.WriteSample(self.stream, &sample)
        }
    }
}

impl Encoder for Writer {
    fn push(&mut self, frame: &Flat) -> Result<(), String> {
        self.send(frame).map_err(said)
    }

    fn finish(self: Box<Self>) -> Result<(), String> {
        // SAFETY: nothing is sent after this.
        unsafe { self.writer.Finalize() }.map_err(said)
    }
}
