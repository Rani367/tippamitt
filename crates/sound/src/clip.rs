//! Sounds in memory. macOS unpacks the files, and only here.

use crate::{RATE, SoundError};
use objc2_audio_toolbox::{
    ExtAudioFileDispose, ExtAudioFileOpenURL, ExtAudioFileRead, ExtAudioFileRef, ExtAudioFileSeek,
    ExtAudioFileSetProperty, kExtAudioFileProperty_ClientDataFormat,
};
use objc2_core_audio_types::{
    AudioBuffer, AudioBufferList, AudioStreamBasicDescription, kAudioFormatFlagIsFloat,
    kAudioFormatFlagIsPacked, kAudioFormatFlagIsSignedInteger, kAudioFormatLinearPCM,
};
use objc2_core_foundation::CFURL;
use std::{path::Path, ptr::NonNull};

/// Left and right.
pub type Frame<S> = [S; 2];

/// One sound, ready to be played. Sixteen bits are far more than quiet sounds from a packed file need, and half the
/// memory of floats.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clip {
    pub(crate) frames: Box<[Frame<i16>]>,
}

impl Clip {
    pub fn new(frames: Vec<Frame<i16>>) -> Self {
        Self {
            frames: frames.into(),
        }
    }

    /// `length` frames of a file, after the first `skip`.
    pub fn read(path: &Path, skip: usize, length: usize) -> Result<Self, SoundError> {
        let frames = read_frames(path, skip, Some(length))?;
        if frames.len() == length {
            Ok(Self::new(frames))
        } else {
            Err(SoundError::Length {
                file: path.into(),
                wanted: length,
                found: frames.len(),
            })
        }
    }

    pub fn len(&self) -> usize {
        self.frames.len()
    }

    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }
}

/// A number that macOS can write samples as.
pub trait Sample: Copy + Default {
    const FLAGS: u32;
}
impl Sample for i16 {
    const FLAGS: u32 = kAudioFormatFlagIsSignedInteger;
}
impl Sample for f32 {
    const FLAGS: u32 = kAudioFormatFlagIsFloat;
}

struct File(ExtAudioFileRef);

impl Drop for File {
    fn drop(&mut self) {
        // SAFETY: opened by `read_frames`, and closed only here.
        unsafe { ExtAudioFileDispose(self.0) };
    }
}

/// Every frame after the first `skip`, at 48 kHz and in stereo, and `most` of them at most.
pub fn read_frames<S: Sample>(
    path: &Path,
    skip: usize,
    most: Option<usize>,
) -> Result<Vec<Frame<S>>, SoundError> {
    const PIECE: usize = 16_384;
    let check = |status: i32| match status {
        0 => Ok(()),
        status => Err(SoundError::Unreadable(path.into(), status)),
    };
    let url = CFURL::from_file_path(path).ok_or_else(|| SoundError::Unreadable(path.into(), 0))?;
    let mut file: ExtAudioFileRef = std::ptr::null_mut();
    // SAFETY: the address is a live local that receives the file.
    check(unsafe { ExtAudioFileOpenURL(&url, NonNull::from(&mut file)) })?;
    let file = File(file);
    let size = size_of::<Frame<S>>() as u32;
    let mut format = AudioStreamBasicDescription {
        mSampleRate: f64::from(RATE),
        mFormatID: kAudioFormatLinearPCM,
        mFormatFlags: S::FLAGS | kAudioFormatFlagIsPacked,
        mBytesPerPacket: size,
        mFramesPerPacket: 1,
        mBytesPerFrame: size,
        mChannelsPerFrame: 2,
        mBitsPerChannel: size * 4,
        mReserved: 0,
    };
    // SAFETY: the file is open, and the description is a live local of the size that is given.
    check(unsafe {
        ExtAudioFileSetProperty(
            file.0,
            kExtAudioFileProperty_ClientDataFormat,
            size_of::<AudioStreamBasicDescription>() as u32,
            NonNull::from(&mut format).cast(),
        )
    })?;
    if skip > 0 {
        // SAFETY: the file is open.
        check(unsafe { ExtAudioFileSeek(file.0, skip as i64) })?;
    }
    let mut out: Vec<Frame<S>> = Vec::with_capacity(most.unwrap_or(0));
    loop {
        let have = out.len();
        let room = most.map_or(PIECE, |most| (most - have).min(PIECE));
        if room == 0 {
            break;
        }
        out.resize(have + room, Frame::default());
        let mut frames = room as u32;
        let mut list = AudioBufferList {
            mNumberBuffers: 1,
            mBuffers: [AudioBuffer {
                mNumberChannels: 2,
                mDataByteSize: frames * size,
                mData: out[have..].as_mut_ptr().cast(),
            }],
        };
        // SAFETY: the list describes `room` frames of `out`, which stays where it is during the call.
        let status = unsafe {
            ExtAudioFileRead(file.0, NonNull::from(&mut frames), NonNull::from(&mut list))
        };
        out.truncate(have + frames as usize);
        check(status)?;
        if frames == 0 {
            break;
        }
    }
    Ok(out)
}
