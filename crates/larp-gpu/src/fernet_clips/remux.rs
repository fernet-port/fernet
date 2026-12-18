//! Joins the replay buffer's segments into one clip without encoding
//! again: Media Foundation's source reader gives each file's compressed
//! samples, and a sink writer given the same types writes them as they are.
//!
//! The clip starts at the first key frame at or after `from` (each segment
//! starts with one, and the encoder makes one every two seconds) and ends
//! at `to`; the sound from that key frame on.

use std::path::{Path, PathBuf};

use windows::Win32::Media::MediaFoundation::*;
use windows::core::HSTRING;

const VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
const AUDIO: u32 = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;
const ALL: u32 = MF_SOURCE_READER_ALL_STREAMS.0 as u32;
const END: u32 = MF_SOURCE_READERF_ENDOFSTREAM.0 as u32;

fn reader(path: &Path) -> windows::core::Result<IMFSourceReader> {
    // SAFETY: Media Foundation calls with live arguments.
    unsafe { MFCreateSourceReaderFromURL(&HSTRING::from(path.as_os_str()), None) }
}

/// Every sample of `stream` of `reader`, with its time.
fn samples(reader: &IMFSourceReader, stream: u32) -> windows::core::Result<Vec<(i64, IMFSample)>> {
    let mut out = Vec::new();
    // SAFETY: reads of a reader of ours.
    unsafe {
        loop {
            let mut flags = 0u32;
            let mut time = 0i64;
            let mut sample: Option<IMFSample> = None;
            reader.ReadSample(stream, 0, None, Some(&mut flags), Some(&mut time), Some(&mut sample))?;
            if let Some(sample) = sample {
                out.push((time, sample));
            }
            if flags & END != 0 {
                break;
            }
        }
    }
    Ok(out)
}

fn key(sample: &IMFSample) -> bool {
    // SAFETY: a plain attribute read.
    unsafe { sample.GetUINT32(&MFSampleExtension_CleanPoint).unwrap_or(0) != 0 }
}

/// Joins `parts` (each a file and the absolute times it spans, in order)
/// from `from` to `to` (absolute, 100 ns) into `out`. Returns the clip's
/// length in seconds.
pub(super) fn join(parts: &[(PathBuf, i64, i64)], from: i64, to: i64, out: &Path) -> Result<f64, String> {
    let e = |what: &'static str| move |err: windows::core::Error| format!("{what}: {err}");
    let first = parts.first().ok_or("nothing to join")?;
    let probe = reader(&first.0).map_err(e("reader"))?;
    // SAFETY: Media Foundation calls with live arguments.
    unsafe {
        let video_type = probe.GetNativeMediaType(VIDEO, 0).map_err(e("video type"))?;
        let audio_type = probe.GetNativeMediaType(AUDIO, 0).ok();
        drop(probe);
        let mut attrs: Option<IMFAttributes> = None;
        MFCreateAttributes(&mut attrs, 1).map_err(e("attributes"))?;
        let attrs = attrs.ok_or("no attributes")?;
        attrs.SetGUID(&MF_TRANSCODE_CONTAINERTYPE, &MFTranscodeContainerType_MPEG4).map_err(e("container"))?;
        let sink = MFCreateSinkWriterFromURL(&HSTRING::from(out.as_os_str()), None, &attrs).map_err(e("writer"))?;
        let v = sink.AddStream(&video_type).map_err(e("video stream"))?;
        sink.SetInputMediaType(v, &video_type, None).map_err(e("video input"))?;
        let a = match &audio_type {
            Some(t) => {
                let a = sink.AddStream(t).map_err(e("sound stream"))?;
                sink.SetInputMediaType(a, t, None).map_err(e("sound input"))?;
                Some(a)
            }
            None => None,
        };
        sink.BeginWriting().map_err(e("begin"))?;

        // The first key frame at or after `from`: the clip's zero.
        let mut base: Option<i64> = None;
        let mut last_video = -1i64;
        let mut last_audio = -1i64;
        let mut written = 0usize;
        for (path, start, _) in parts {
            let r = reader(path).map_err(e("reader"))?;
            r.SetStreamSelection(ALL, false).map_err(e("streams"))?;
            r.SetStreamSelection(VIDEO, true).map_err(e("video"))?;
            if a.is_some() {
                let _ = r.SetStreamSelection(AUDIO, true);
            }
            for (time, sample) in samples(&r, VIDEO).map_err(e("video samples"))? {
                let at = start + time;
                if at > to {
                    break;
                }
                if base.is_none() {
                    if at + 1 < from || !key(&sample) {
                        continue;
                    }
                    base = Some(at);
                }
                let Some(zero) = base else { continue };
                let rel = (at - zero).max(last_video + 1);
                sample.SetSampleTime(rel).map_err(e("video time"))?;
                sink.WriteSample(v, &sample).map_err(e("video write"))?;
                last_video = rel;
                written += 1;
            }
            if let (Some(a), Some(zero)) = (a, base) {
                for (time, sample) in samples(&r, AUDIO).map_err(e("sound samples"))? {
                    let at = start + time;
                    if at < zero {
                        continue;
                    }
                    if at > to {
                        break;
                    }
                    let rel = (at - zero).max(last_audio + 1);
                    sample.SetSampleTime(rel).map_err(e("sound time"))?;
                    sink.WriteSample(a, &sample).map_err(e("sound write"))?;
                    last_audio = rel;
                }
            }
        }
        if written == 0 {
            return Err("no frame in the clip's time".into());
        }
        sink.Finalize().map_err(e("finish"))?;
        Ok(last_video.max(0) as f64 / 10_000_000.0)
    }
}
