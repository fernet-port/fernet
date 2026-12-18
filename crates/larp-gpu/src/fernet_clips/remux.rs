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

/// One stream of `path` alone (a reader per stream: nothing waits in the
/// reader for a stream not being read).
fn stream_of(path: &Path, stream: u32) -> windows::core::Result<Vec<(i64, IMFSample)>> {
    let r = reader(path)?;
    // SAFETY: plain calls on a reader of ours.
    unsafe {
        r.SetStreamSelection(ALL, false)?;
        r.SetStreamSelection(stream, true)?;
    }
    samples(&r, stream)
}

/// Joins `parts` (each a file and the absolute times it spans, in order)
/// from `from` to `to` (absolute, 100 ns) into `out`. Returns the clip's
/// length in seconds.
///
/// The samples of both streams are written in time order, interleaved: the
/// MP4 sink asks for each stream in turn, and a writer given a whole stream
/// before the other waits for the other forever (with throttling; it is off
/// here as well).
pub(super) fn join(parts: &[(PathBuf, i64, i64)], from: i64, to: i64, out: &Path) -> Result<f64, String> {
    let e = |what: &'static str| move |err: windows::core::Error| format!("{what}: {err}");
    let first = parts.first().ok_or("nothing to join")?;
    let probe = reader(&first.0).map_err(e("reader"))?;
    // SAFETY: Media Foundation calls with live arguments.
    unsafe {
        let video_type = probe.GetNativeMediaType(VIDEO, 0).map_err(e("video type"))?;
        let audio_type = probe.GetNativeMediaType(AUDIO, 0).ok();
        drop(probe);

        // Every sample, with its absolute time; video first at equal times.
        let mut items: Vec<(i64, bool, IMFSample)> = Vec::new();
        for (path, start, _) in parts {
            for (time, sample) in stream_of(path, VIDEO).map_err(e("video samples"))? {
                items.push((start + time, true, sample));
            }
            if audio_type.is_some() {
                for (time, sample) in stream_of(path, AUDIO).map_err(e("sound samples"))? {
                    items.push((start + time, false, sample));
                }
            }
        }
        // The clip's zero: the first key frame at or after `from`.
        let zero = items
            .iter()
            .filter(|(at, video, sample)| *video && *at + 1 >= from && *at <= to && key(sample))
            .map(|(at, _, _)| *at)
            .min()
            .ok_or("no key frame in the clip's time")?;
        items.retain(|(at, _, _)| *at >= zero && *at <= to);
        items.sort_by_key(|(at, video, _)| (*at, !*video));

        let mut attrs: Option<IMFAttributes> = None;
        MFCreateAttributes(&mut attrs, 2).map_err(e("attributes"))?;
        let attrs = attrs.ok_or("no attributes")?;
        attrs.SetGUID(&MF_TRANSCODE_CONTAINERTYPE, &MFTranscodeContainerType_MPEG4).map_err(e("container"))?;
        attrs.SetUINT32(&MF_SINK_WRITER_DISABLE_THROTTLING, 1).map_err(e("throttling"))?;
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

        let mut last = [-1i64; 2];
        let mut frames = 0usize;
        for (at, video, sample) in &items {
            let (stream, n) = match (video, a) {
                (true, _) => (v, 0),
                (false, Some(a)) => (a, 1),
                (false, None) => continue,
            };
            let rel = (at - zero).max(last[n] + 1);
            sample.SetSampleTime(rel).map_err(e("time"))?;
            sink.WriteSample(stream, sample).map_err(e("write"))?;
            last[n] = rel;
            if *video {
                frames += 1;
            }
        }
        if frames == 0 {
            return Err("no frame in the clip's time".into());
        }
        sink.Finalize().map_err(e("finish"))?;
        Ok(last[0].max(0) as f64 / 10_000_000.0)
    }
}
