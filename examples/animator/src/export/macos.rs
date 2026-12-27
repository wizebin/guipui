use std::path::Path;
use std::ptr::{NonNull, null_mut};
use std::slice;
use std::sync::mpsc::channel;
use std::thread;
use std::time::Duration;

use block2::RcBlock;
use objc2::AnyThread;
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::AnyObject;
use objc2_av_foundation::{
    AVAssetWriter, AVAssetWriterInput, AVAssetWriterInputPixelBufferAdaptor, AVAssetWriterStatus, AVFileTypeMPEG4,
    AVFileTypeQuickTimeMovie, AVMediaTypeVideo, AVVideoAverageBitRateKey, AVVideoCodecKey, AVVideoCodecTypeH264,
    AVVideoColorPrimaries_ITU_R_709_2, AVVideoColorPrimariesKey, AVVideoColorPropertiesKey,
    AVVideoCompressionPropertiesKey, AVVideoHeightKey, AVVideoTransferFunction_ITU_R_709_2, AVVideoTransferFunctionKey,
    AVVideoWidthKey, AVVideoYCbCrMatrix_ITU_R_709_2, AVVideoYCbCrMatrixKey,
};
use objc2_core_media::CMTime;
use objc2_core_video::{
    CVAttachmentMode, CVPixelBuffer, CVPixelBufferCreate, CVPixelBufferGetBaseAddress, CVPixelBufferGetBytesPerRow,
    CVPixelBufferLockBaseAddress, CVPixelBufferLockFlags, CVPixelBufferUnlockBaseAddress,
    kCVImageBufferColorPrimaries_ITU_R_709_2, kCVImageBufferColorPrimariesKey,
    kCVImageBufferTransferFunction_ITU_R_709_2, kCVImageBufferTransferFunctionKey,
    kCVImageBufferYCbCrMatrix_ITU_R_709_2, kCVImageBufferYCbCrMatrixKey, kCVPixelFormatType_32BGRA, kCVReturnSuccess,
};
use objc2_foundation::{NSDictionary, NSNumber, NSString, NSURL};

use crate::export::Kind;
use crate::export::video::{Encoder, Shape};
use crate::raster::Flat;

const WAIT: Duration = Duration::from_millis(1);

type Settings = NSDictionary<NSString, AnyObject>;

struct Writer {
    writer: Retained<AVAssetWriter>,
    input: Retained<AVAssetWriterInput>,
    adaptor: Retained<AVAssetWriterInputPixelBufferAdaptor>,
    shape: Shape,
    pushed: i64,
}

fn settings(pairs: &[(Option<&NSString>, &AnyObject)]) -> Retained<Settings> {
    let (keys, values): (Vec<&NSString>, Vec<&AnyObject>) =
        pairs.iter().filter_map(|(key, value)| Some(((*key)?, *value))).unzip();
    NSDictionary::from_slices(&keys, &values)
}

fn named(name: Option<&'static NSString>) -> Result<&'static AnyObject, String> {
    name.map(AsRef::as_ref).ok_or_else(|| "This version of macOS can't write it.".to_owned())
}

fn output_settings(shape: Shape) -> Result<Retained<Settings>, String> {
    let number = |number: u32| NSNumber::new_u32(number);
    let (width, height, bits) = (number(shape.width), number(shape.height), number(shape.bit_rate()));
    // SAFETY: these are constants of the frameworks.
    unsafe {
        let compression = settings(&[(AVVideoAverageBitRateKey, &bits)]);
        let colors = settings(&[
            (AVVideoColorPrimariesKey, named(AVVideoColorPrimaries_ITU_R_709_2)?),
            (AVVideoTransferFunctionKey, named(AVVideoTransferFunction_ITU_R_709_2)?),
            (AVVideoYCbCrMatrixKey, named(AVVideoYCbCrMatrix_ITU_R_709_2)?),
        ]);
        Ok(settings(&[
            (AVVideoCodecKey, named(AVVideoCodecTypeH264)?),
            (AVVideoWidthKey, &width),
            (AVVideoHeightKey, &height),
            (AVVideoColorPropertiesKey, &colors),
            (AVVideoCompressionPropertiesKey, &compression),
        ]))
    }
}

pub fn open(kind: Kind, path: &Path, shape: Shape) -> Result<Box<dyn Encoder>, String> {
    let place = NSString::from_str(path.to_str().ok_or("The file's name can't be used.")?);
    let options = output_settings(shape)?;
    // SAFETY: called with values of the documented types, on the one thread the writer stays on.
    unsafe {
        let container = if kind == Kind::Mov { AVFileTypeQuickTimeMovie } else { AVFileTypeMPEG4 };
        let (container, video) = container.zip(AVMediaTypeVideo).ok_or("This version of macOS can't write it.")?;
        let url = NSURL::fileURLWithPath(&place);
        let writer = AVAssetWriter::assetWriterWithURL_fileType_error(&url, container)
            .map_err(|error| error.localizedDescription().to_string())?;
        if !writer.canApplyOutputSettings_forMediaType(Some(&options), video) {
            return Err("The canvas is a size macOS can't make into video.".to_owned());
        }
        let input = AVAssetWriterInput::assetWriterInputWithMediaType_outputSettings(video, Some(&options));
        input.setExpectsMediaDataInRealTime(false);
        input.setMediaTimeScale(i32::from(shape.rate) * 100);
        let adaptor = AVAssetWriterInputPixelBufferAdaptor::initWithAssetWriterInput_sourcePixelBufferAttributes(
            AVAssetWriterInputPixelBufferAdaptor::alloc(),
            &input,
            None,
        );
        if !writer.canAddInput(&input) {
            return Err("macOS can't write that kind of video.".to_owned());
        }
        writer.addInput(&input);
        writer.setShouldOptimizeForNetworkUse(true);
        let encoder = Writer { writer, input, adaptor, shape, pushed: 0 };
        if !encoder.writer.startWriting() {
            return Err(encoder.complaint());
        }
        encoder.writer.startSessionAtSourceTime(CMTime::new(0, i32::from(shape.rate)));
        Ok(Box::new(encoder))
    }
}

impl Writer {
    fn complaint(&self) -> String {
        // SAFETY: a plain read.
        let error = unsafe { self.writer.error() };
        error.map_or("macOS couldn't write the video.".to_owned(), |error| error.localizedDescription().to_string())
    }

    fn buffer(&self, frame: &Flat) -> Result<Retained<CVPixelBuffer>, String> {
        let (width, height) = (frame.width as usize, frame.height as usize);
        let mut made: *mut CVPixelBuffer = null_mut();
        // SAFETY: `made` is only used when the call says it succeeded, and holds the one reference it was made with.
        // The bytes are written between locking and unlocking, within the rows the buffer says it has.
        unsafe {
            let result =
                CVPixelBufferCreate(None, width, height, kCVPixelFormatType_32BGRA, None, NonNull::from(&mut made));
            let buffer = match (result == kCVReturnSuccess).then(|| Retained::from_raw(made)).flatten() {
                Some(buffer) => buffer,
                None => return Err("There isn't enough memory for the video.".to_owned()),
            };
            // Saying they're the video's own colours stops them being converted.
            let colors = [
                (kCVImageBufferColorPrimariesKey, kCVImageBufferColorPrimaries_ITU_R_709_2),
                (kCVImageBufferTransferFunctionKey, kCVImageBufferTransferFunction_ITU_R_709_2),
                (kCVImageBufferYCbCrMatrixKey, kCVImageBufferYCbCrMatrix_ITU_R_709_2),
            ];
            for (key, value) in colors {
                buffer.set_attachment(key, value, CVAttachmentMode::ShouldPropagate);
            }
            CVPixelBufferLockBaseAddress(&buffer, CVPixelBufferLockFlags(0));
            let stride = CVPixelBufferGetBytesPerRow(&buffer);
            let base = CVPixelBufferGetBaseAddress(&buffer).cast::<u8>();
            for (row, pixels) in frame.pixels.chunks_exact(width).enumerate() {
                let line = slice::from_raw_parts_mut(base.add(row * stride), width * 4);
                for (to, [red, green, blue, alpha]) in line.as_chunks_mut::<4>().0.iter_mut().zip(pixels) {
                    *to = [*blue, *green, *red, *alpha];
                }
            }
            CVPixelBufferUnlockBaseAddress(&buffer, CVPixelBufferLockFlags(0));
            Ok(buffer)
        }
    }
}

impl Encoder for Writer {
    fn push(&mut self, frame: &Flat) -> Result<(), String> {
        autoreleasepool(|_| {
            // SAFETY: plain calls, on the thread that made the writer.
            unsafe {
                while !self.input.isReadyForMoreMediaData() {
                    if self.writer.status() != AVAssetWriterStatus::Writing {
                        return Err(self.complaint());
                    }
                    thread::sleep(WAIT);
                }
                let at = CMTime::new(self.pushed, i32::from(self.shape.rate));
                self.pushed += 1;
                match self.adaptor.appendPixelBuffer_withPresentationTime(&*self.buffer(frame)?, at) {
                    true => Ok(()),
                    false => Err(self.complaint()),
                }
            }
        })
    }

    fn finish(self: Box<Self>) -> Result<(), String> {
        let (done, finished) = channel();
        let told = RcBlock::new(move || {
            done.send(()).ok();
        });
        // SAFETY: the block owns what it uses, and sending is safe from any thread.
        unsafe {
            self.input.markAsFinished();
            self.writer.endSessionAtSourceTime(CMTime::new(self.pushed, i32::from(self.shape.rate)));
            self.writer.finishWritingWithCompletionHandler(&told);
            finished.recv().ok();
            match self.writer.status() {
                AVAssetWriterStatus::Completed => Ok(()),
                _ => Err(self.complaint()),
            }
        }
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        // SAFETY: does nothing unless it's still writing.
        unsafe {
            if self.writer.status() == AVAssetWriterStatus::Writing {
                self.writer.cancelWriting();
            }
        }
    }
}
