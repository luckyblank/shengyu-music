//! One sample clock for local files and HTTP range readers. Symphonia timestamps
//! are fractions of a second, including when the fraction is exactly zero.
use rodio::{source::SeekError, Source};
use std::time::Duration;
use symphonia::{
    core::{
        audio::SampleBuffer,
        codecs::{CodecParameters, Decoder, DecoderOptions},
        errors::Error,
        formats::{FormatOptions, FormatReader, SeekMode, SeekTo},
        io::{MediaSource, MediaSourceStream},
        meta::MetadataOptions,
        probe::Hint,
        units::{Time, TimeBase},
    },
    default::{get_codecs, get_probe},
};

fn length(parameters: &CodecParameters) -> Option<Duration> {
    let frames = parameters.n_frames?;
    let time = parameters
        .time_base
        .or_else(|| {
            parameters
                .sample_rate
                .filter(|&r| r != 0)
                .map(|r| TimeBase::new(1, r))
        })?
        .calc_time(frames);
    Duration::try_from_secs_f64(time.seconds as f64 + time.frac)
        .ok()
        .filter(|d| !d.is_zero() && d.as_secs() < 604800)
}

pub struct Samples {
    input: Box<dyn FormatReader>,
    decoder: Box<dyn Decoder>,
    id: u32,
    base: Option<TimeBase>,
    duration: Option<Duration>,
    rate: u32,
    channels: u16,
    buffer: Option<SampleBuffer<f32>>,
    index: usize,
}
impl Samples {
    pub fn open(file: impl MediaSource + 'static) -> Result<Self, String> {
        let reader = MediaSourceStream::new(Box::new(file), Default::default());
        let options = FormatOptions {
            enable_gapless: true,
            ..Default::default()
        };
        let input = get_probe()
            .format(&Hint::new(), reader, &options, &MetadataOptions::default())
            .map_err(|_| "无法识别音频容器")?
            .format;
        let (id, params, decoder) = input
            .tracks()
            .iter()
            .find_map(|track| {
                let decoder = get_codecs()
                    .make(&track.codec_params, &DecoderOptions::default())
                    .ok()?;
                Some((track.id, track.codec_params.clone(), decoder))
            })
            .ok_or("没有可解码的音轨")?;
        let mut audio = Self {
            input,
            decoder,
            id,
            base: params.time_base,
            duration: length(&params),
            rate: 0,
            channels: 0,
            buffer: None,
            index: 0,
        };
        if !audio.refill() {
            return Err("未能读取有效的音频帧".into());
        }
        Ok(audio)
    }
    fn refill(&mut self) -> bool {
        for _ in 0..256 {
            let Ok(packet) = self.input.next_packet() else {
                return false;
            };
            if packet.track_id() != self.id {
                continue;
            }
            let audio = match self.decoder.decode(&packet) {
                Ok(block) => block,
                Err(Error::DecodeError(_)) => continue,
                Err(_) => return false,
            };
            let spec = *audio.spec();
            let count = spec.channels.count();
            if !(1..=8).contains(&count)
                || !(8000..=384000).contains(&spec.rate)
                || audio.capacity() > 4_194_304 / count
            {
                return false;
            }
            if audio.frames() == 0 {
                continue;
            }
            if self.rate != 0 && (self.rate != spec.rate || self.channels != count as u16) {
                return false;
            }
            self.channels = count as u16;
            self.rate = spec.rate;
            let needed = audio.capacity() * count;
            if self.buffer.as_ref().is_none_or(|b| b.capacity() < needed) {
                self.buffer = Some(SampleBuffer::new(audio.capacity() as u64, spec))
            }
            let Some(buf) = self.buffer.as_mut() else {
                return false;
            };
            buf.copy_interleaved_ref(audio);
            self.index = 0;
            return true;
        }
        false
    }
}
impl Iterator for Samples {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        if self.buffer.as_ref().is_none_or(|b| self.index >= b.len()) && !self.refill() {
            return None;
        }
        let sample = *self.buffer.as_ref()?.samples().get(self.index)?;
        self.index += 1;
        Some(sample)
    }
}
impl Source for Samples {
    fn current_frame_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> u16 {
        self.channels
    }
    fn sample_rate(&self) -> u32 {
        self.rate
    }
    fn total_duration(&self) -> Option<Duration> {
        self.duration
    }
    fn try_seek(&mut self, position: Duration) -> Result<(), SeekError> {
        let target = self
            .duration
            .map(|end| position.min(end.saturating_sub(Duration::from_millis(1))))
            .unwrap_or(position);
        let result = self
            .input
            .seek(
                SeekMode::Accurate,
                SeekTo::Time {
                    time: Time::from(target.as_secs_f64()),
                    track_id: Some(self.id),
                },
            )
            .map_err(|e| SeekError::Other(Box::new(e)))?;
        self.decoder.reset();
        self.buffer = None;
        // A demuxer seeks to a packet boundary. Discard only the unrequested
        // frames, keeping all channels aligned for the first returned sample.
        if let Some(base) = self.base {
            let t = base.calc_time(result.required_ts.saturating_sub(result.actual_ts));
            let mut skip = ((t.seconds as f64 + t.frac) * f64::from(self.rate)).round() as usize;
            skip = skip.saturating_mul(self.channels as usize);
            while skip > 0 && self.refill() {
                let n = self.buffer.as_ref().map_or(0, |b| b.len()).min(skip);
                self.index = n;
                skip -= n;
            }
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn integer_and_fractional_durations_are_exact() {
        for (frames, expected) in [(8000, 1.0), (8032, 1.004), (128 * 8000, 128.)] {
            let mut p = CodecParameters::new();
            p.with_time_base(TimeBase::new(1, 8000))
                .with_n_frames(frames);
            assert_eq!(length(&p), Some(Duration::from_secs_f64(expected)))
        }
    }
}
