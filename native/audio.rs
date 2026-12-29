//! Native playback and signal processing. The output device is opened lazily.
use rodio::{OutputStream, OutputStreamHandle, Sink, Source};
use std::f32::consts::PI;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const BANDS: [f32; 5] = [60.0, 250.0, 1000.0, 4000.0, 12000.0];
const FFT_SIZE: usize = 2048;

struct Controls {
    volume: AtomicU32,
    effect: AtomicU32,
    sleep_gain: AtomicU32,
    eq: Mutex<[f32; 5]>,
    eq_revision: AtomicU64,
}

impl Controls {
    fn new() -> Self {
        Self {
            volume: AtomicU32::new(0.68_f32.to_bits()),
            effect: AtomicU32::new(0),
            sleep_gain: AtomicU32::new(1f32.to_bits()),
            eq: Mutex::new([0.0; 5]),
            eq_revision: AtomicU64::new(0),
        }
    }
}

#[derive(Default)]
struct Envelope {
    target: AtomicU32,
    seconds: AtomicU32,
    revision: AtomicU64,
}

impl Envelope {
    fn set(&self, target: f32, seconds: f32) {
        self.target.store(target.to_bits(), Ordering::Relaxed);
        self.seconds.store(seconds.to_bits(), Ordering::Relaxed);
        self.revision.fetch_add(1, Ordering::Release);
    }
}

struct Playback {
    sink: Sink,
    envelope: Arc<Envelope>,
    spectrum: Arc<Mutex<[f32; 32]>>,
    duration: f32,
}

struct Retiring {
    playback: Playback,
    stop_at: Instant,
}

#[derive(Clone)]
struct Restart {
    id: usize,
    seconds: f32,
}

pub struct Audio {
    // OutputStream must outlive every sink. It is deliberately the final field.
    handle: Option<OutputStreamHandle>,
    controls: Arc<Controls>,
    current: Option<Playback>,
    retiring: Vec<Retiring>,
    pause_at: Option<Instant>,
    requested_playing: bool,
    naturally_finished: bool,
    restart: Option<Restart>,
    output: Option<OutputStream>,
}

impl Default for Audio {
    fn default() -> Self {
        Self::new()
    }
}

impl Audio {
    pub fn new() -> Self {
        Self {
            handle: None,
            controls: Arc::new(Controls::new()),
            current: None,
            retiring: Vec::new(),
            pause_at: None,
            requested_playing: false,
            naturally_finished: false,
            restart: None,
            output: None,
        }
    }

    fn device(&mut self) -> Result<&OutputStreamHandle, String> {
        if self.handle.is_none() {
            let (output, handle) =
                OutputStream::try_default().map_err(|e| format!("无法打开音频输出设备：{e}"))?;
            self.output = Some(output);
            self.handle = Some(handle);
        }
        self.handle.as_ref().ok_or_else(|| "音频设备不可用".into())
    }

    pub fn demo(&mut self, id: usize, seconds: f32, fade: f32) -> Result<(), String> {
        if id >= RECIPES.len() {
            return Err("演示曲目编号应为 0 到 5".into());
        }
        if !seconds.is_finite() || !(0.0..=86400.0).contains(&seconds) || seconds == 0.0 {
            return Err("演示曲目时长必须大于零且不超过一天".into());
        }
        self.start(
            DemoSource::new(id, seconds),
            finite(fade, 0.0).clamp(0.0, 12.0),
        )?;
        self.restart = Some(Restart { id, seconds });
        Ok(())
    }

    pub fn stream(
        &mut self,
        source: impl Source<Item = f32> + Send + 'static,
    ) -> Result<(), String> {
        self.start(source, 0.12)?;
        self.restart = None;
        Ok(())
    }

    pub fn buffered(&mut self, source: crate::streaming::Stream, fade: f32) -> Result<(), String> {
        self.start(source, fade)?;
        self.restart = None;
        Ok(())
    }

    fn start(
        &mut self,
        source: impl Source<Item = f32> + Send + 'static,
        fade: f32,
    ) -> Result<(), String> {
        if source.channels() == 0 || source.sample_rate() == 0 {
            return Err("音频来源的声道数或采样率无效".into());
        }
        let duration = source
            .total_duration()
            .map(|d| d.as_secs_f32())
            .unwrap_or(0.0);
        let sink = Sink::try_new(self.device()?).map_err(|e| format!("无法创建播放通道：{e}"))?;
        let envelope = Arc::new(Envelope::default());
        envelope.set(1.0, if fade > 0.0 { fade } else { 0.012 });
        let spectrum = Arc::new(Mutex::new([0.0; 32]));
        let processor = Processor::new(
            source,
            self.controls.clone(),
            envelope.clone(),
            spectrum.clone(),
        );
        // Set up a new sink completely before replacing the previous source.
        sink.pause();
        sink.append(processor);
        self.clear_retiring();
        if let Some(previous) = self.current.take() {
            let seconds = if fade > 0.0 { fade } else { 0.025 };
            previous.envelope.set(0.0, seconds);
            self.retiring.push(Retiring {
                playback: previous,
                stop_at: Instant::now() + Duration::from_secs_f32(seconds + 0.02),
            });
        }
        sink.play();
        self.current = Some(Playback {
            sink,
            envelope,
            spectrum,
            duration,
        });
        self.pause_at = None;
        self.requested_playing = true;
        self.naturally_finished = false;
        self.tick();
        Ok(())
    }

    pub fn pause(&mut self) {
        if !self.requested_playing {
            return;
        }
        self.clear_retiring();
        self.requested_playing = false;
        if let Some(current) = &self.current {
            current.envelope.set(0.0, 0.045);
            self.pause_at = Some(Instant::now() + Duration::from_millis(55));
        }
    }

    pub fn resume(&mut self) {
        self.pause_at = None;
        if let Some(current) = &self.current {
            if !current.sink.empty() {
                current.envelope.set(1.0, 0.1);
                current.sink.play();
                self.requested_playing = true;
                self.naturally_finished = false;
            }
        }
    }

    pub fn stop(&mut self) {
        self.clear_retiring();
        if let Some(current) = self.current.take() {
            current.envelope.set(0.0, 0.045);
            current.sink.play();
            self.retiring.push(Retiring {
                playback: current,
                stop_at: Instant::now() + Duration::from_millis(60),
            });
        }
        self.requested_playing = false;
        self.naturally_finished = false;
        self.pause_at = None;
        self.restart = None;
    }

    pub fn seek(&mut self, secs: f32) -> Result<(), String> {
        if !secs.is_finite() {
            return Err("播放位置必须是有限数值".into());
        }
        if self.current.as_ref().is_some_and(|p| p.sink.empty()) {
            let restart = self.restart.clone().ok_or("播放已结束，请重新播放后定位")?;
            let resume = self.requested_playing;
            self.demo(restart.id, restart.seconds, 0.)?;
            if !resume {
                if let Some(current) = &self.current {
                    current.sink.pause();
                }
                self.requested_playing = false;
            }
        }
        self.clear_retiring();
        let current = self.current.as_ref().ok_or("没有可以定位的音频")?;
        let target = if current.duration > 0.0 {
            secs.clamp(0.0, current.duration)
        } else {
            secs.max(0.0)
        };
        current
            .sink
            .try_seek(Duration::from_secs_f32(target))
            .map_err(|e| format!("此音频无法定位到指定位置：{e}"))?;
        current
            .envelope
            .set(if self.requested_playing { 1.0 } else { 0.0 }, 0.025);
        self.naturally_finished = false;
        if let Ok(mut spectrum) = current.spectrum.lock() {
            *spectrum = [0.0; 32];
        }
        Ok(())
    }

    pub fn set_volume(&mut self, value: f32) {
        self.controls.volume.store(
            finite(value, 0.0).clamp(0.0, 1.0).to_bits(),
            Ordering::Relaxed,
        );
    }

    pub fn set_effect(&self, effect: usize) {
        self.controls
            .effect
            .store(effect.min(4) as u32, Ordering::Release)
    }
    pub fn set_sleep_gain(&self, gain: f32) {
        self.controls
            .sleep_gain
            .store(gain.clamp(0., 1.).to_bits(), Ordering::Relaxed)
    }
    /// Gains are in decibels at 60, 250, 1000, 4000 and 12000 Hz.
    pub fn set_eq(&mut self, gains: [f32; 5]) {
        if let Ok(mut eq) = self.controls.eq.lock() {
            *eq = gains.map(|g| finite(g, 0.0).clamp(-12.0, 12.0));
            self.controls.eq_revision.fetch_add(1, Ordering::Release);
        }
    }

    pub fn tick(&mut self) {
        let now = Instant::now();
        self.retiring.retain(|item| {
            if now >= item.stop_at || item.playback.sink.empty() {
                item.playback.sink.stop();
                false
            } else {
                true
            }
        });
        if self.pause_at.is_some_and(|at| now >= at) {
            if let Some(current) = &self.current {
                current.sink.pause();
            }
            self.pause_at = None;
        }
        if self.requested_playing && self.current.as_ref().is_some_and(|p| p.sink.empty()) {
            self.requested_playing = false;
            self.naturally_finished = true;
        }
    }

    pub fn position(&self) -> f32 {
        self.current
            .as_ref()
            .map(|p| {
                let elapsed = p.sink.get_pos().as_secs_f32();
                if self.naturally_finished && p.duration > 0.0 {
                    p.duration
                } else if p.duration > 0.0 {
                    elapsed.min(p.duration)
                } else {
                    elapsed
                }
            })
            .unwrap_or(0.0)
    }

    /// Zero denotes an unknown duration, such as a live PCM stream.
    pub fn duration(&self) -> f32 {
        self.current.as_ref().map(|p| p.duration).unwrap_or(0.0)
    }
    pub fn finished(&self) -> bool {
        self.naturally_finished
            || (self.requested_playing && self.current.as_ref().is_some_and(|p| p.sink.empty()))
    }
    pub fn playing(&self) -> bool {
        self.requested_playing
            && self
                .current
                .as_ref()
                .is_some_and(|p| !p.sink.empty() && !p.sink.is_paused())
    }
    pub fn spectrum(&self) -> [f32; 32] {
        if !self.playing() {
            return [0.0; 32];
        }
        self.current
            .as_ref()
            .and_then(|p| p.spectrum.lock().ok().map(|s| *s))
            .unwrap_or([0.0; 32])
    }

    fn clear_retiring(&mut self) {
        for item in self.retiring.drain(..) {
            item.playback.sink.stop();
        }
    }
}

impl Drop for Audio {
    fn drop(&mut self) {
        if let Some(current) = self.current.take() {
            current.sink.stop();
        }
        self.clear_retiring();
    }
}

fn finite(value: f32, fallback: f32) -> f32 {
    if value.is_finite() {
        value
    } else {
        fallback
    }
}

#[derive(Clone, Copy)]
struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

impl Default for Biquad {
    fn default() -> Self {
        Self {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
            z1: 0.0,
            z2: 0.0,
        }
    }
}

impl Biquad {
    fn peaking(&mut self, hz: f32, db: f32, rate: u32) {
        let omega = 2.0 * PI * hz.min(rate as f32 * 0.45) / rate as f32;
        let alpha = omega.sin() / (2.0 * if hz < 200.0 { 0.7 } else { 1.1 });
        let a = 10.0_f32.powf(db / 40.0);
        let denominator = 1.0 + alpha / a;
        self.b0 = (1.0 + alpha * a) / denominator;
        self.b1 = -2.0 * omega.cos() / denominator;
        self.b2 = (1.0 - alpha * a) / denominator;
        self.a1 = self.b1;
        self.a2 = (1.0 - alpha / a) / denominator;
    }
    fn sample(&mut self, input: f32) -> f32 {
        let output = self.b0 * input + self.z1;
        self.z1 = self.b1 * input - self.a1 * output + self.z2;
        self.z2 = self.b2 * input - self.a2 * output;
        if !output.is_finite() {
            self.z1 = 0.0;
            self.z2 = 0.0;
            0.0
        } else {
            output
        }
    }
}

pub const EQ_PRESETS: [(&str, [f32; 5]); 5] = [
    ("原声", [0.; 5]),
    ("流行", [-1., 2., 3., 2., -1.]),
    ("摇滚", [4., 2., -1., 2., 4.]),
    ("人声", [-1., -0.5, 3., 2., 1.]),
    ("夜间", [3., 1., -1., -2., -3.]),
];
pub const EFFECTS: [&str; 5] = ["关闭", "现场", "纯净人声", "重低音", "3D 环绕"];

impl Biquad {
    fn highpass(hz: f32, rate: u32) -> Self {
        let omega = 2. * PI * hz / (rate.max(8000) as f32);
        let c = omega.cos();
        let a = omega.sin() * std::f32::consts::FRAC_1_SQRT_2;
        let b0 = (1. + c) / (2. * (1. + a));
        Self {
            b0,
            b1: -2. * b0,
            b2: b0,
            a1: -2. * c / (1. + a),
            a2: (1. - a) / (1. + a),
            ..Default::default()
        }
    }
    fn low_shelf(hz: f32, db: f32, rate: u32) -> Self {
        let omega = 2. * PI * hz / (rate.max(8000) as f32);
        let a = 10f32.powf(db / 40.);
        let c = omega.cos();
        let slope = omega.sin() * (2. * a).sqrt();
        let u = a + 1.;
        let v = a - 1.;
        let den = u + v * c + slope;
        Self {
            b0: a * (u - v * c + slope) / den,
            b1: 2. * a * (v - u * c) / den,
            b2: a * (u - v * c - slope) / den,
            a1: -2. * (v + u * c) / den,
            a2: (u + v * c - slope) / den,
            ..Default::default()
        }
    }
}
struct FxChannel {
    high: Biquad,
    mid: Biquad,
    shelf: Biquad,
    bass: Biquad,
    room: Vec<f32>,
    cursor: usize,
    delay: usize,
    level: f32,
    attack: f32,
    release: f32,
}
impl FxChannel {
    fn new(rate: u32, ch: usize) -> Self {
        let mut mid = Biquad::default();
        mid.peaking(2800., 3.5, rate.max(8000));
        let mut bass = Biquad::default();
        bass.peaking(55., 4., rate.max(8000));
        let r = rate.max(8000) as f32;
        Self {
            high: Biquad::highpass(180., rate),
            mid,
            shelf: Biquad::low_shelf(90., 7., rate),
            bass,
            room: vec![0.; (r * if ch % 2 == 0 { 0.083 } else { 0.091 }) as usize],
            cursor: 0,
            delay: (r * if ch % 2 == 0 { 0.037 } else { 0.043 }) as usize,
            level: 0.,
            attack: 1. - (-1. / (r * 0.004)).exp(),
            release: 1. - (-1. / (r * 0.24)).exp(),
        }
    }
    fn clear(&mut self) {
        self.room.fill(0.);
        self.cursor = 0;
        self.level = 0.;
        for b in [
            &mut self.high,
            &mut self.mid,
            &mut self.shelf,
            &mut self.bass,
        ] {
            b.z1 = 0.;
            b.z2 = 0.
        }
    }
    fn compress(&mut self, v: f32) -> f32 {
        let amp = v.abs();
        self.level += (amp - self.level)
            * if amp > self.level {
                self.attack
            } else {
                self.release
            };
        let excess = (self.level - 0.48).max(0.);
        v / (1. + excess * 1.55)
    }
    fn process(&mut self, v: f32, mode: u32, pan: f32) -> f32 {
        let sample = match mode {
            1 => {
                let k = self.cursor;
                let echo = self.room[k];
                let early = self.room[(k + self.room.len() - self.delay) % self.room.len()];
                self.room[k] = (v + 0.42 * echo + 0.19 * early).clamp(-2., 2.);
                self.cursor = (k + 1) % self.room.len();
                0.87 * v + 0.21 * early + 0.13 * echo
            }
            2 => self.mid.sample(self.high.sample(v)),
            3 => self.bass.sample(self.shelf.sample(v)),
            4 => return v * (1. + pan).sqrt(),
            _ => return v,
        };
        self.compress(sample)
    }
}
/// All delay lines are allocated at source construction. Presets fade through
/// dry audio to avoid abrupt jumps. No mutex or allocation per output sample.
struct Effects {
    mode: u32,
    target: u32,
    wet: f32,
    step: f32,
    pan: f32,
    phase: f32,
    delta: f32,
    units: Vec<FxChannel>,
}
impl Effects {
    fn new(rate: u32, channels: usize) -> Self {
        Self {
            mode: 0,
            target: 0,
            wet: 0.,
            step: 1. / (rate.max(1) as f32 * 0.012),
            pan: 0.,
            phase: 0.,
            delta: 2. * PI * 0.12 / rate.max(1) as f32,
            units: (0..channels).map(|i| FxChannel::new(rate, i)).collect(),
        }
    }
    fn clear(&mut self) {
        self.wet = 0.;
        self.phase = 0.;
        self.pan = 0.;
        for unit in &mut self.units {
            unit.clear()
        }
    }
    fn advance(&mut self) {
        if self.mode != self.target {
            self.wet = (self.wet - self.step).max(0.);
            if self.wet == 0. {
                self.clear();
                self.mode = self.target;
            }
        }
        if self.mode == 0 {
            return;
        }
        if self.mode == self.target {
            self.wet = (self.wet + self.step).min(1.)
        }
        if self.mode == 4 && self.units.len() > 1 {
            self.pan = self.phase.sin() * 0.65;
            self.phase += self.delta;
            if self.phase > 2. * PI {
                self.phase -= 2. * PI
            }
        }
    }
    fn sample(&mut self, channel: usize, input: f32) -> f32 {
        if self.mode == 0 {
            return input;
        }
        let pan = match channel {
            0 => -self.pan,
            1 => self.pan,
            _ => 0.,
        };
        let wet = self.units[channel].process(input, self.mode, pan);
        input + (wet - input) * self.wet
    }
}

struct Processor<S> {
    effects: Effects,
    source: S,
    controls: Arc<Controls>,
    envelope: Arc<Envelope>,
    spectrum: Arc<Mutex<[f32; 32]>>,
    rate: u32,
    channels: usize,
    channel: usize,
    frames: u64,
    eq_revision: u64,
    envelope_revision: u64,
    filters: Vec<[Biquad; 5]>,
    gain: f32,
    target: f32,
    increment: f32,
    remaining: u64,
    volume: f32,
    volume_alpha: f32,
    mono: f32,
    samples: Vec<f32>,
}

impl<S: Source<Item = f32>> Processor<S> {
    fn new(
        source: S,
        controls: Arc<Controls>,
        envelope: Arc<Envelope>,
        spectrum: Arc<Mutex<[f32; 32]>>,
    ) -> Self {
        let rate = source.sample_rate().max(1);
        let channels = usize::from(source.channels().max(1));
        let volume = f32::from_bits(controls.volume.load(Ordering::Relaxed));
        Self {
            source,
            controls,
            envelope,
            spectrum,
            rate,
            channels,
            channel: 0,
            frames: 0,
            eq_revision: u64::MAX,
            effects: Effects::new(rate, channels),
            envelope_revision: u64::MAX,
            filters: vec![[Biquad::default(); 5]; channels],
            gain: 0.0,
            target: 1.0,
            increment: 0.0,
            remaining: 0,
            volume,
            volume_alpha: 1.0 - (-1.0 / (rate as f32 * 0.02)).exp(),
            mono: 0.0,
            samples: Vec::with_capacity(FFT_SIZE),
        }
    }

    fn update_controls(&mut self) {
        self.effects.target = self.controls.effect.load(Ordering::Acquire);
        let revision = self.envelope.revision.load(Ordering::Acquire);
        if revision != self.envelope_revision {
            self.envelope_revision = revision;
            self.target = f32::from_bits(self.envelope.target.load(Ordering::Relaxed));
            let seconds = f32::from_bits(self.envelope.seconds.load(Ordering::Relaxed));
            self.remaining = (seconds * self.rate as f32).max(1.0) as u64;
            self.increment = (self.target - self.gain) / self.remaining as f32;
        }
        let revision = self.controls.eq_revision.load(Ordering::Acquire);
        if revision != self.eq_revision {
            if let Ok(eq) = self.controls.eq.try_lock() {
                for channel in &mut self.filters {
                    for (i, filter) in channel.iter_mut().enumerate() {
                        filter.peaking(BANDS[i], eq[i], self.rate);
                    }
                }
                self.eq_revision = revision;
            }
        }
    }
}

impl<S: Source<Item = f32>> Iterator for Processor<S> {
    type Item = f32;
    fn next(&mut self) -> Option<Self::Item> {
        let input = self.source.next()?;
        if self.channel == 0 {
            let rate = self.source.sample_rate().max(1);
            let channels = usize::from(self.source.channels().max(1));
            if rate != self.rate || channels != self.channels {
                self.rate = rate;
                self.channels = channels;
                self.filters = vec![[Biquad::default(); 5]; channels];
                self.effects = Effects::new(rate, channels);
                self.eq_revision = u64::MAX;
                self.volume_alpha = 1.0 - (-1.0 / (rate as f32 * 0.02)).exp();
                self.samples.clear();
            }
            if self.frames % 128 == 0 {
                self.update_controls();
            }
            self.effects.advance();
            let target_volume = f32::from_bits(self.controls.volume.load(Ordering::Relaxed))
                * f32::from_bits(self.controls.sleep_gain.load(Ordering::Relaxed));
            self.volume += (target_volume - self.volume) * self.volume_alpha;
            if self.remaining > 0 {
                self.gain += self.increment;
                self.remaining -= 1;
                if self.remaining == 0 {
                    self.gain = self.target;
                }
            }
        }
        let mut value = finite(input, 0.0);
        for filter in &mut self.filters[self.channel] {
            value = filter.sample(value);
        }
        value = self.effects.sample(self.channel, value);
        value = (value * self.gain * self.volume).clamp(-1.0, 1.0);
        self.mono += value / self.channels as f32;
        self.channel += 1;
        if self.channel == self.channels {
            self.channel = 0;
            self.frames += 1;
            self.samples.push(self.mono);
            self.mono = 0.0;
            if self.samples.len() == FFT_SIZE {
                let bins = analyse(&self.samples, self.rate);
                if let Ok(mut spectrum) = self.spectrum.try_lock() {
                    for i in 0..32 {
                        spectrum[i] = spectrum[i] * 0.55 + bins[i] * 0.45;
                    }
                }
                self.samples.clear();
            }
        }
        Some(value)
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.source.size_hint()
    }
}

impl<S: Source<Item = f32>> Source for Processor<S> {
    fn current_frame_len(&self) -> Option<usize> {
        self.source.current_frame_len()
    }
    fn channels(&self) -> u16 {
        self.source.channels()
    }
    fn sample_rate(&self) -> u32 {
        self.source.sample_rate()
    }
    fn total_duration(&self) -> Option<Duration> {
        self.source.total_duration()
    }
    fn try_seek(&mut self, pos: Duration) -> Result<(), rodio::source::SeekError> {
        self.source.try_seek(pos)?;
        self.samples.clear();
        self.channel = 0;
        self.mono = 0.0;
        self.filters.fill([Biquad::default(); 5]);
        self.effects.clear();
        self.eq_revision = u64::MAX;
        self.gain = 0.0;
        self.envelope_revision = u64::MAX;
        Ok(())
    }
}

/// A Hann-windowed radix-2 FFT of actual output PCM, grouped logarithmically.
fn analyse(samples: &[f32], rate: u32) -> [f32; 32] {
    let n = samples.len();
    let mut real = vec![0.0_f32; n];
    let mut imaginary = vec![0.0_f32; n];
    for (i, sample) in samples.iter().enumerate() {
        real[i] = sample * (0.5 - 0.5 * (2.0 * PI * i as f32 / (n - 1) as f32).cos());
    }
    let mut reversed = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while reversed & bit != 0 {
            reversed ^= bit;
            bit >>= 1;
        }
        reversed ^= bit;
        if i < reversed {
            real.swap(i, reversed);
        }
    }
    let mut length = 2;
    while length <= n {
        let angle = -2.0 * PI / length as f32;
        let (wi, wr) = angle.sin_cos();
        for start in (0..n).step_by(length) {
            let (mut ur, mut ui) = (1.0, 0.0);
            for j in 0..length / 2 {
                let a = start + j;
                let b = a + length / 2;
                let tr = ur * real[b] - ui * imaginary[b];
                let ti = ur * imaginary[b] + ui * real[b];
                real[b] = real[a] - tr;
                imaginary[b] = imaginary[a] - ti;
                real[a] += tr;
                imaginary[a] += ti;
                (ur, ui) = (ur * wr - ui * wi, ur * wi + ui * wr);
            }
        }
        length *= 2;
    }
    let high = (rate as f32 * 0.48).clamp(31.0, 16000.0);
    std::array::from_fn(|i| {
        let low_hz = 30.0 * (high / 30.0).powf(i as f32 / 32.0);
        let high_hz = 30.0 * (high / 30.0).powf((i + 1) as f32 / 32.0);
        let start = ((low_hz * n as f32 / rate as f32) as usize)
            .max(1)
            .min(n / 2 - 1);
        let end = ((high_hz * n as f32 / rate as f32).ceil() as usize)
            .max(start + 1)
            .min(n / 2);
        let amplitude = (start..end)
            .map(|j| (real[j] * real[j] + imaginary[j] * imaginary[j]).sqrt() * 4.0 / n as f32)
            .fold(0.0_f32, f32::max);
        if amplitude <= 0.00001 {
            0.0
        } else {
            ((20.0 * amplitude.log10() + 72.0) / 72.0).clamp(0.0, 1.0)
        }
    })
}

// These six recipes come from the existing user-provided demo catalog.
#[derive(Clone, Copy)]
struct Recipe {
    bpm: f32,
    root: f32,
    mode: usize,
    chords: [[i32; 4]; 2],
    texture: usize,
    drums: f32,
    brightness: f32,
    reverb: f32,
}

const RECIPES: [Recipe; 6] = [
    Recipe {
        bpm: 74.0,
        root: 56.0,
        mode: 0,
        chords: [[0, 3, 8, 7], [0, 3, 5, 7]],
        texture: 0,
        drums: 0.14,
        brightness: 0.38,
        reverb: 0.9,
    },
    Recipe {
        bpm: 96.0,
        root: 50.0,
        mode: 1,
        chords: [[0, 10, 5, 7], [0, 8, 3, 10]],
        texture: 1,
        drums: 0.32,
        brightness: 0.6,
        reverb: 0.66,
    },
    Recipe {
        bpm: 66.0,
        root: 52.0,
        mode: 0,
        chords: [[0, 5, 9, 7], [0, 5, 7, 3]],
        texture: 2,
        drums: 0.05,
        brightness: 0.52,
        reverb: 1.0,
    },
    Recipe {
        bpm: 104.0,
        root: 45.0,
        mode: 1,
        chords: [[0, 3, 7, 10], [0, 7, 10, 3]],
        texture: 1,
        drums: 0.5,
        brightness: 0.46,
        reverb: 0.55,
    },
    Recipe {
        bpm: 70.0,
        root: 57.0,
        mode: 2,
        chords: [[0, 9, 7, 4], [0, 4, 9, 7]],
        texture: 2,
        drums: 0.08,
        brightness: 0.72,
        reverb: 0.95,
    },
    Recipe {
        bpm: 60.0,
        root: 48.0,
        mode: 0,
        chords: [[0, 3, 5, 7], [0, 8, 3, 7]],
        texture: 0,
        drums: 0.02,
        brightness: 0.3,
        reverb: 1.1,
    },
];

#[derive(Clone, Copy)]
struct Voice {
    start: f64,
    length: f32,
    hz: f32,
    level: f32,
    kind: u8,
    seed: u32,
}

impl Voice {
    fn sample(self, time: f64) -> f32 {
        let age = (time - self.start) as f32;
        if age < 0.0 || age >= self.length {
            return 0.0;
        }
        let phase = 2.0 * PI * self.hz * age;
        let triangle = |p: f32| 2.0 / PI * p.sin().asin();
        let (wave, env) = match self.kind {
            0 => (
                (triangle(phase * 0.99654) + triangle(phase * 1.00347)) * 0.5,
                (age / (self.length * 0.25)).min(1.0)
                    * ((self.length - age) / (self.length * 0.18)).min(1.0),
            ),
            1 => (
                phase.sin() * 0.82 + (phase * 2.0).sin() * 0.13 + (phase * 3.0).sin() * 0.05,
                (-3.0 * age / self.length).exp(),
            ),
            2 => (
                phase.sin() + (phase * 2.76).sin() * 0.32 + (phase * 5.4).sin() * 0.1,
                (-4.0 * age / self.length).exp(),
            ),
            3 => (
                phase.sin() + triangle(phase * 0.5) * 0.35,
                (-3.0 * (age - self.length * 0.5).max(0.0) / self.length).exp(),
            ),
            4 => {
                let decay = (38.0_f32 / 140.0).ln() / 0.28;
                let p = 2.0 * PI * 140.0 * ((decay * age).exp() - 1.0) / decay;
                (p.sin(), (-18.0 * age).exp())
            }
            5 => {
                let index = (age * 44100.0) as u32;
                let noise = |x: u32| {
                    let mut x = x.wrapping_mul(0x9e3779b1) ^ self.seed;
                    x ^= x >> 16;
                    x = x.wrapping_mul(0x85ebca6b);
                    x ^= x >> 13;
                    (x as f32 / u32::MAX as f32) * 2.0 - 1.0
                };
                (
                    (noise(index) - noise(index.wrapping_sub(1))) * 0.5,
                    (-48.0 * age).exp(),
                )
            }
            _ => (
                (phase.sin() + (phase * 1.005).sin()) * 0.5,
                (age / 0.4).min(1.0)
                    * (-3.0 * (age - self.length * 0.5).max(0.0) / self.length).exp(),
            ),
        };
        // Short attack and release ramps avoid discontinuities when voices expire.
        self.level * wave * env * (age / 0.004).min(1.0) * ((self.length - age) / 0.025).min(1.0)
    }
}

struct DemoSource {
    id: usize,
    recipe: Recipe,
    frame: u64,
    frames: u64,
    next_step: u64,
    channel: usize,
    pending: [f32; 2],
    voices: Vec<Voice>,
    delays: [Vec<f32>; 2],
    delay_at: usize,
}

impl DemoSource {
    fn new(id: usize, seconds: f32) -> Self {
        Self {
            id,
            recipe: RECIPES[id],
            frame: 0,
            frames: (seconds as f64 * 44100.0) as u64,
            next_step: 0,
            channel: 0,
            pending: [0.0; 2],
            voices: Vec::new(),
            delays: [vec![0.0; 13231], vec![0.0; 17657]],
            delay_at: 0,
        }
    }
    fn rand(&self, number: u64, tag: &str) -> f32 {
        let mut h = (self.id as u32 + 1) ^ (number as u32).wrapping_mul(0x9e3779b1);
        for b in tag.bytes() {
            h = (h ^ u32::from(b)).wrapping_mul(0x01000193);
        }
        h = (h ^ (h >> 16)).wrapping_mul(0x85ebca6b);
        h ^= h >> 13;
        (h & 0xffffff) as f32 / 16777216.0
    }
    fn note(&self, degree: i32) -> f32 {
        let scale: &[i32] = match self.recipe.mode {
            1 => &[0, 2, 3, 5, 7, 9, 10],
            2 => &[0, 2, 4, 6, 7, 9, 11],
            _ => &[0, 3, 5, 7, 10],
        };
        self.recipe.root + scale[degree.rem_euclid(scale.len() as i32) as usize] as f32
    }
    fn add(&mut self, start: f64, note: f32, length: f32, level: f32, kind: u8) {
        self.voices.push(Voice {
            start,
            length,
            hz: 440.0 * 2.0_f32.powf((note - 69.0) / 12.0),
            level,
            kind,
            seed: (start * 44100.0) as u32 ^ self.id as u32,
        });
    }
    fn schedule(&mut self, index: u64) {
        let r = self.recipe;
        let step_seconds = 60.0 / r.bpm / 4.0;
        let bar = index / 16;
        let step = index % 16;
        let chord = r.chords[bar as usize % 2];
        let start = index as f64 * step_seconds as f64;
        if r.texture == 0 && (step == 0 || step == 8) {
            let note = self.note(chord[if step == 0 { 0 } else { 1 }]);
            self.add(start, note, 60.0 / r.bpm * 8.0, 0.09, 0);
            self.add(start, note + 7.0, 60.0 / r.bpm * 8.0, 0.055, 0);
            self.add(start, note + 12.0, 60.0 / r.bpm * 7.0, 0.05, 0);
        }
        let melody_seed = self.rand(bar, "m");
        let every = if r.texture == 1 {
            if melody_seed > 0.75 {
                3
            } else {
                4
            }
        } else if melody_seed > 0.62 {
            4
        } else {
            8
        };
        if step.is_multiple_of(every) {
            let degree = (self.rand(index, "d") * 5.0) as i32;
            let octave = if self.rand(index, "o") > 0.72 { 12 } else { 0 };
            let note = self.note(chord[degree as usize % 4] + degree + octave);
            self.add(
                start,
                note,
                if every == 8 { 7.0 } else { 2.6 } * step_seconds,
                if r.texture == 2 { 0.1 } else { 0.12 },
                if r.texture == 2 { 2 } else { 1 },
            );
        }
        if step % 2 == 0 {
            let octave = if self.rand(index, "b") > 0.8 {
                -12.0
            } else {
                -24.0
            };
            self.add(
                start,
                self.note(chord[if step % 8 == 0 { 0 } else { 2 }]) + octave,
                step_seconds * 1.8,
                0.16,
                3,
            );
        }
        if r.drums > 0.04 {
            if step % 2 == 0 && self.rand(index, "h") < r.drums * 1.6 {
                self.add(
                    start,
                    0.0,
                    0.1,
                    0.028 * (0.7 + self.rand(index, "hv") * 0.6),
                    5,
                );
            }
            if step == 0 || step == 10 {
                self.add(start, 0.0, 0.35, 0.34, 4);
            }
            if step == 14 && self.rand(bar, "s") < r.drums {
                self.add(start, 0.0, 0.35, 0.22, 4);
            }
        }
        if step == 3 && self.rand(bar, "x") < 0.24 + r.brightness * 0.3 {
            self.add(start, self.note(4) + 24.0, step_seconds * 5.0, 0.03, 2);
        }
        if step == 0 && self.rand(bar, "shine") < r.brightness * 0.22 {
            self.add(start, self.note(2) + 24.0, 60.0 / r.bpm * 4.0, 0.016, 6);
        }
    }
}

impl Iterator for DemoSource {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        if self.frame >= self.frames {
            return None;
        }
        if self.channel == 0 {
            let time = self.frame as f64 / 44100.0;
            let step_seconds = (60.0 / self.recipe.bpm / 4.0) as f64;
            while self.next_step as f64 * step_seconds <= time {
                self.schedule(self.next_step);
                self.next_step += 1;
            }
            if self.frame % 256 == 0 {
                self.voices.retain(|v| time - v.start < v.length as f64);
            }
            let dry = self.voices.iter().map(|v| v.sample(time)).sum::<f32>() * 0.85;
            let remaining = (self.frames - self.frame) as f32 / 44100.0;
            let ending = (remaining / 0.35).min(1.0);
            for channel in 0..2 {
                let len = self.delays[channel].len();
                let at = self.delay_at % len;
                let echo = self.delays[channel][at];
                self.delays[channel][at] = dry * 0.2 + echo * (0.3 + self.recipe.reverb * 0.15);
                self.pending[channel] = (dry + echo * 0.5) * ending;
            }
            self.delay_at += 1;
        }
        let value = self.pending[self.channel];
        self.channel += 1;
        if self.channel == 2 {
            self.channel = 0;
            self.frame += 1;
        }
        Some(value)
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        let left = ((self.frames - self.frame) * 2).saturating_sub(self.channel as u64) as usize;
        (left, Some(left))
    }
}

impl Source for DemoSource {
    fn current_frame_len(&self) -> Option<usize> {
        Some(self.size_hint().0)
    }
    fn channels(&self) -> u16 {
        2
    }
    fn sample_rate(&self) -> u32 {
        44100
    }
    fn total_duration(&self) -> Option<Duration> {
        Some(Duration::from_secs_f64(self.frames as f64 / 44100.0))
    }
    fn try_seek(&mut self, position: Duration) -> Result<(), rodio::source::SeekError> {
        self.frame = ((position.as_secs_f64() * 44100.0) as u64).min(self.frames);
        self.channel = 0;
        self.voices.clear();
        self.pending = [0.0; 2];
        self.delays.iter_mut().for_each(|line| line.fill(0.0));
        let time = self.frame as f64 / 44100.0;
        let step_seconds = (60.0 / self.recipe.bpm / 4.0) as f64;
        self.next_step = ((time - 10.0).max(0.0) / step_seconds).floor() as u64;
        while self.next_step as f64 * step_seconds < time {
            self.schedule(self.next_step);
            self.next_step += 1;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An in-memory fixture. It never opens an output stream or an audio device.
    #[derive(Clone)]
    struct Pcm {
        data: Vec<f32>,
        at: usize,
        channels: u16,
        rate: u32,
    }

    impl Pcm {
        fn constant(value: f32, frames: usize, channels: u16, rate: u32) -> Self {
            Self {
                data: vec![value; frames * usize::from(channels)],
                at: 0,
                channels,
                rate,
            }
        }
    }

    impl Iterator for Pcm {
        type Item = f32;
        fn next(&mut self) -> Option<f32> {
            let value = self.data.get(self.at).copied()?;
            self.at += 1;
            Some(value)
        }
        fn size_hint(&self) -> (usize, Option<usize>) {
            let remaining = self.data.len() - self.at;
            (remaining, Some(remaining))
        }
    }

    impl Source for Pcm {
        fn current_frame_len(&self) -> Option<usize> {
            Some(self.data.len() - self.at)
        }
        fn channels(&self) -> u16 {
            self.channels
        }
        fn sample_rate(&self) -> u32 {
            self.rate
        }
        fn total_duration(&self) -> Option<Duration> {
            Some(Duration::from_secs_f64(
                self.data.len() as f64 / f64::from(self.channels) / f64::from(self.rate),
            ))
        }
        fn try_seek(&mut self, position: Duration) -> Result<(), rodio::source::SeekError> {
            let frame = (position.as_secs_f64() * f64::from(self.rate)) as usize;
            self.at = frame
                .saturating_mul(usize::from(self.channels))
                .min(self.data.len());
            Ok(())
        }
    }

    fn unity_controls() -> Arc<Controls> {
        let controls = Arc::new(Controls::new());
        controls.volume.store(1.0_f32.to_bits(), Ordering::Relaxed);
        controls
    }

    fn fixture_processor(
        source: Pcm,
        controls: Arc<Controls>,
        envelope: Arc<Envelope>,
    ) -> Processor<Pcm> {
        Processor::new(source, controls, envelope, Arc::new(Mutex::new([0.0; 32])))
    }

    #[test]
    fn effect_response_and_seek_reset() {
        for rate in [8000, 44100, 48000] {
            for mode in 0..=4 {
                let mut fx = Effects::new(rate, 2);
                fx.target = mode;
                let mut tail = 0f32;
                let mut left = 0.;
                let mut right = 0.;
                for i in 0..rate {
                    fx.advance();
                    let input = if mode == 1 {
                        if i == rate / 8 {
                            0.2
                        } else {
                            0.
                        }
                    } else {
                        0.04
                    };
                    left = fx.sample(0, input);
                    right = fx.sample(1, input);
                    assert!(left.is_finite() && right.is_finite());
                    if i > rate / 8 + 1 {
                        tail = tail.max(left.abs())
                    }
                }
                match mode {
                    0 => assert_eq!(left, 0.04),
                    1 => assert!(tail > 0.01),
                    2 => assert!(left.abs() < 0.0001),
                    3 => assert!(left > 0.065),
                    4 => assert!(left < 0.04 && right > 0.04),
                    _ => unreachable!(),
                }
                fx.clear();
                for _ in 0..rate / 5 {
                    fx.advance();
                    assert_eq!(fx.sample(0, 0.), 0.)
                }
                fx.target = 0;
                for _ in 0..rate / 10 {
                    fx.advance()
                }
                assert_eq!(fx.sample(1, 0.15), 0.15);
            }
        }
    }
    #[test]
    fn original_demos_have_finite_signal_and_seekable_lengths() {
        for id in 0..6 {
            let mut demo = DemoSource::new(id, 0.1);
            let samples: Vec<f32> = demo.by_ref().collect();
            assert_eq!(samples.len(), 8820);
            assert!(samples.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
            assert!(samples.iter().any(|s| s.abs() > 0.001));
            demo.try_seek(Duration::from_secs_f32(0.05)).unwrap();
            assert!(demo.next().is_some());
        }
    }

    #[test]
    fn flat_equalizer_is_transparent_and_gain_is_stable() {
        let mut filter = Biquad::default();
        filter.peaking(1000.0, 0.0, 44100);
        for n in 0..1000 {
            let sample = (n as f32 * 0.19).sin() * 0.5;
            assert!((filter.sample(sample) - sample).abs() < 0.00001);
        }
        filter.peaking(1000.0, 12.0, 44100);
        for n in 0..44100 {
            assert!(filter.sample((n as f32 * 0.14).sin()).is_finite());
        }
    }

    #[test]
    fn spectrum_detects_pcm_and_preserves_silence() {
        assert!(analyse(&[0.0; FFT_SIZE], 44100).iter().all(|v| *v == 0.0));
        let samples: Vec<f32> = (0..FFT_SIZE)
            .map(|i| (2.0 * PI * 1000.0 * i as f32 / 44100.0).sin() * 0.5)
            .collect();
        let bins = analyse(&samples, 44100);
        let strongest = bins
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .unwrap()
            .0;
        assert!((16..20).contains(&strongest));
        assert!(bins[strongest] > 0.8);
    }

    #[test]
    fn constructing_engine_does_not_require_a_device() {
        let mut audio = Audio::new();
        assert!(!audio.playing());
        assert!(!audio.finished());
        assert_eq!(audio.position(), 0.0);
        assert_eq!(audio.duration(), 0.0);
        assert!(audio.seek(f32::NAN).is_err());
        assert!(audio.demo(6, 1.0, 0.0).is_err());
        assert!(audio.demo(0, f32::INFINITY, 0.0).is_err());
        audio.set_eq([f32::NAN, 500.0, -500.0, 0.0, 0.0]);
        audio.set_volume(f32::NAN);
        audio.tick();
    }

    #[test]
    fn demos_repeat_exactly_and_each_recipe_produces_a_distinct_signal() {
        let mut rendered = Vec::new();
        for id in 0..RECIPES.len() {
            let first: Vec<f32> = DemoSource::new(id, 0.5).collect();
            let second: Vec<f32> = DemoSource::new(id, 0.5).collect();
            assert_eq!(
                first, second,
                "recipe {id} changed between identical renders"
            );
            rendered.push(first);
        }
        for a in 0..rendered.len() {
            for b in a + 1..rendered.len() {
                assert_ne!(
                    rendered[a], rendered[b],
                    "recipes {a} and {b} generated the same signal"
                );
            }
        }
    }

    #[test]
    fn demo_progress_counts_stereo_frames_and_seeking_clamps_to_the_end() {
        let mut demo = DemoSource::new(0, 4.0);
        assert_eq!(demo.total_duration(), Some(Duration::from_secs(4)));
        assert_eq!(demo.size_hint(), (352800, Some(352800)));
        assert!(demo.next().is_some());
        assert_eq!((demo.frame, demo.channel), (0, 1));
        assert!(demo.next().is_some());
        assert_eq!((demo.frame, demo.channel), (1, 0));
        assert_eq!(demo.current_frame_len(), Some(352798));

        demo.try_seek(Duration::from_millis(1500)).unwrap();
        assert_eq!((demo.frame, demo.channel), (66150, 0));
        assert_eq!(demo.size_hint(), (220500, Some(220500)));
        assert_eq!(demo.total_duration(), Some(Duration::from_secs(4)));
        demo.try_seek(Duration::from_secs(100)).unwrap();
        assert_eq!(demo.frame, demo.frames);
        assert_eq!(demo.size_hint(), (0, Some(0)));
        assert_eq!(demo.next(), None);
        assert_eq!(demo.next(), None);

        demo.try_seek(Duration::ZERO).unwrap();
        let restarted: Vec<_> = demo.take(8192).collect();
        let fresh: Vec<_> = DemoSource::new(0, 4.0).take(8192).collect();
        assert_eq!(restarted, fresh);
    }

    #[test]
    fn repeated_seek_reconstructs_the_same_synth_voices_without_stale_audio() {
        for id in 0..RECIPES.len() {
            let position = Duration::from_millis(2750);
            let mut used = DemoSource::new(id, 8.0);
            used.by_ref().take(4096).for_each(drop);
            used.try_seek(position).unwrap();
            let first: Vec<_> = used.by_ref().take(8192).collect();
            used.try_seek(position).unwrap();
            let repeated: Vec<_> = used.take(8192).collect();
            let mut fresh = DemoSource::new(id, 8.0);
            fresh.try_seek(position).unwrap();
            let direct: Vec<_> = fresh.take(8192).collect();
            assert_eq!(
                first, repeated,
                "recipe {id} retained state across repeated seeks"
            );
            assert_eq!(
                first, direct,
                "recipe {id} depends on audio played before seeking"
            );
        }
    }

    #[test]
    fn every_equalizer_band_matches_its_requested_decibel_gain() {
        let rate = 48000;
        for hz in BANDS {
            for db in [-12.0_f32, -6.0, 6.0, 12.0] {
                let mut filter = Biquad::default();
                filter.peaking(hz, db, rate);
                let (mut input_power, mut output_power) = (0.0_f64, 0.0_f64);
                for i in 0..rate * 2 {
                    let input = (2.0 * PI * hz * i as f32 / rate as f32).sin() * 0.1;
                    let output = filter.sample(input);
                    assert!(output.is_finite());
                    if i >= rate {
                        input_power += f64::from(input).powi(2);
                        output_power += f64::from(output).powi(2);
                    }
                }
                let measured_db = 10.0 * (output_power / input_power).log10();
                assert!(
                    (measured_db - f64::from(db)).abs() < 0.3,
                    "{hz} Hz requested {db} dB, measured {measured_db} dB"
                );
            }
        }
    }

    #[test]
    fn flat_five_band_chain_is_transparent_at_common_sample_rates() {
        for rate in [8000, 22050, 44100, 48000, 96000] {
            let mut chain = [Biquad::default(); 5];
            for (filter, hz) in chain.iter_mut().zip(BANDS) {
                filter.peaking(hz, 0.0, rate);
            }
            for i in 0..4096 {
                let input = (i as f32 * 0.173).sin() * 0.4;
                let output = chain
                    .iter_mut()
                    .fold(input, |sample, filter| filter.sample(sample));
                assert!(
                    (input - output).abs() < 0.00001,
                    "flat EQ changed PCM at {rate} Hz"
                );
            }
        }
    }

    #[test]
    fn fft_places_tones_in_their_logarithmic_bands_at_multiple_rates() {
        for rate in [8000_u32, 44100, 48000] {
            let high = (rate as f32 * 0.48).min(16000.0);
            for target in [12_usize, 18, 26] {
                let ideal_hz = 30.0 * (high / 30.0).powf((target as f32 + 0.5) / 32.0);
                let hz = (ideal_hz * FFT_SIZE as f32 / rate as f32).round() * rate as f32
                    / FFT_SIZE as f32;
                let samples: Vec<_> = (0..FFT_SIZE)
                    .map(|i| (TAU_FOR_TEST * hz * i as f32 / rate as f32).sin() * 0.25)
                    .collect();
                let bins = analyse(&samples, rate);
                let strongest = bins
                    .iter()
                    .enumerate()
                    .max_by(|a, b| a.1.total_cmp(b.1))
                    .unwrap()
                    .0;
                assert!(
                    strongest.abs_diff(target) <= 1,
                    "{rate} Hz: {hz} Hz tone landed in band {strongest}, expected {target}"
                );
                assert!(bins[strongest] > 0.7);
                assert!(bins
                    .iter()
                    .all(|value| value.is_finite() && (0.0..=1.0).contains(value)));
            }
        }
    }

    const TAU_FOR_TEST: f32 = 2.0 * PI;

    #[test]
    fn fft_level_changes_with_input_amplitude() {
        let peak = |amplitude: f32| {
            let samples: Vec<_> = (0..FFT_SIZE)
                .map(|i| (2.0 * PI * 1000.0 * i as f32 / 48000.0).sin() * amplitude)
                .collect();
            analyse(&samples, 48000).into_iter().fold(0.0_f32, f32::max)
        };
        assert!(peak(0.8) > peak(0.008) + 0.4);
    }

    #[test]
    fn processor_envelope_fades_each_stereo_frame_once_without_channel_imbalance() {
        let envelope = Arc::new(Envelope::default());
        envelope.set(1.0, 0.1);
        let mut processor = fixture_processor(
            Pcm::constant(0.5, 1000, 2, 1000),
            unity_controls(),
            envelope.clone(),
        );
        let fade_in: Vec<_> = processor.by_ref().take(256).collect();
        for frame in fade_in.as_chunks::<2>().0.iter() {
            assert_eq!(frame[0], frame[1]);
        }
        assert!(fade_in[0] > 0.0 && fade_in[0] < 0.01);
        assert!((fade_in[198] - 0.5).abs() < 0.00001);
        assert!(fade_in
            .as_chunks::<2>()
            .0
            .iter()
            .map(|f| f[0])
            .collect::<Vec<_>>()
            .windows(2)
            .all(|pair| pair[1] >= pair[0]));

        // Control revisions are checked every 128 frames. We are on that boundary.
        envelope.set(0.0, 0.1);
        let fade_out: Vec<_> = processor.by_ref().take(200).collect();
        for frame in fade_out.as_chunks::<2>().0.iter() {
            assert_eq!(frame[0], frame[1]);
        }
        assert!(fade_out[0] < 0.5 && fade_out[0] > 0.49);
        assert_eq!(fade_out[198], 0.0);
        assert!(fade_out
            .as_chunks::<2>()
            .0
            .iter()
            .map(|f| f[0])
            .collect::<Vec<_>>()
            .windows(2)
            .all(|pair| pair[1] <= pair[0]));
    }

    #[test]
    fn volume_changes_are_smoothed_and_converge_to_silence() {
        let controls = unity_controls();
        let envelope = Arc::new(Envelope::default());
        envelope.set(1.0, 0.0);
        let mut processor = fixture_processor(
            Pcm::constant(0.5, 1000, 1, 1000),
            controls.clone(),
            envelope,
        );
        assert_eq!(processor.next(), Some(0.5));
        controls.volume.store(0.0_f32.to_bits(), Ordering::Relaxed);
        let muted: Vec<_> = processor.by_ref().take(150).collect();
        assert!(muted[0] > 0.4 && muted[0] < 0.5);
        assert!(muted.windows(2).all(|pair| pair[1] <= pair[0]));
        assert!(muted.last().unwrap().abs() < 0.001);
        controls.volume.store(1.0_f32.to_bits(), Ordering::Relaxed);
        let restored: Vec<_> = processor.take(200).collect();
        assert!(restored.windows(2).all(|pair| pair[1] >= pair[0]));
        assert!((restored.last().unwrap() - 0.5).abs() < 0.0001);
    }

    #[test]
    fn processor_seek_clears_filter_memory_and_resets_to_a_stereo_frame() {
        let controls = unity_controls();
        *controls.eq.lock().unwrap() = [0.0, 0.0, 12.0, 0.0, 0.0];
        controls.eq_revision.store(1, Ordering::Release);
        let envelope = Arc::new(Envelope::default());
        envelope.set(1.0, 0.0);
        let mut processor =
            fixture_processor(Pcm::constant(0.25, 48000, 2, 48000), controls, envelope);
        processor.by_ref().take(301).for_each(drop);
        assert_eq!(processor.channel, 1);
        assert!(!processor.samples.is_empty());
        processor.try_seek(Duration::from_millis(250)).unwrap();
        assert_eq!(processor.source.at, 24000);
        assert_eq!(processor.channel, 0);
        assert_eq!(processor.mono, 0.0);
        assert!(processor.samples.is_empty());
        assert_eq!(processor.gain, 0.0);
        assert!(processor
            .filters
            .iter()
            .flatten()
            .all(|f| f.z1 == 0.0 && f.z2 == 0.0));
        assert_eq!(processor.total_duration(), Some(Duration::from_secs(1)));
        assert_eq!(processor.size_hint(), (72000, Some(72000)));
        assert_eq!(processor.next(), processor.next());
    }

    #[test]
    fn processor_sanitizes_nonfinite_samples_and_bounds_overloaded_pcm() {
        let controls = unity_controls();
        let envelope = Arc::new(Envelope::default());
        envelope.set(1.0, 0.0);
        let source = Pcm {
            data: vec![
                f32::NAN,
                f32::INFINITY,
                f32::NEG_INFINITY,
                40.0,
                -40.0,
                0.25,
            ],
            at: 0,
            channels: 1,
            rate: 48000,
        };
        let samples: Vec<_> = fixture_processor(source, controls, envelope).collect();
        assert_eq!(samples, [0.0, 0.0, 0.0, 1.0, -1.0, 0.25]);
    }

    #[test]
    fn source_completion_and_position_can_be_observed_without_an_output_device() {
        // The queue is consumed as an iterator in memory. It is never attached
        // to OutputStream, so this test cannot produce audible output.
        let (sink, mut queue) = Sink::new_idle();
        sink.append(Pcm::constant(0.2, 100, 1, 1000));
        let mut audio = Audio::new();
        audio.current = Some(Playback {
            sink,
            envelope: Arc::new(Envelope::default()),
            spectrum: Arc::new(Mutex::new([0.0; 32])),
            duration: 0.1,
        });
        audio.requested_playing = true;
        assert!(audio.playing());
        assert!(!audio.finished());
        queue.by_ref().take(50).for_each(drop);
        assert!((0.035..=0.055).contains(&audio.position()));
        assert!(audio.playing());
        queue.by_ref().take(200).for_each(drop);
        assert!(audio.finished());
        audio.tick();
        assert!(!audio.playing());
        assert!(audio.finished());
        assert!((audio.position() - 0.1).abs() < 0.00001);
        assert!(audio.handle.is_none() && audio.output.is_none());
        audio.stop();
        audio.tick();
        assert!(!audio.finished());
        assert_eq!(audio.position(), 0.0);
        assert_eq!(audio.duration(), 0.0);
    }

    #[test]
    fn engine_controls_clamp_invalid_values_without_touching_a_device() {
        let mut audio = Audio::new();
        audio.set_volume(4.0);
        assert_eq!(
            f32::from_bits(audio.controls.volume.load(Ordering::Relaxed)),
            1.0
        );
        audio.set_volume(-3.0);
        assert_eq!(
            f32::from_bits(audio.controls.volume.load(Ordering::Relaxed)),
            0.0
        );
        audio.set_volume(f32::INFINITY);
        assert_eq!(
            f32::from_bits(audio.controls.volume.load(Ordering::Relaxed)),
            0.0
        );
        audio.set_eq([f32::NAN, 99.0, -99.0, 3.5, -2.25]);
        assert_eq!(
            *audio.controls.eq.lock().unwrap(),
            [0.0, 12.0, -12.0, 3.5, -2.25]
        );
        assert_eq!(audio.spectrum(), [0.0; 32]);
        assert!(audio.handle.is_none() && audio.output.is_none());
    }
}
