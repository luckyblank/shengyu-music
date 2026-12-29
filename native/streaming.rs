//! Bounded in-memory HTTP reader and a decoder running away from the audio callback.
//! A seek changes the epoch. The callback never waits for HTTP, a decoder, or a late
//! packet from before a seek, and time only advances for real samples.
use crate::{library::Track, online};
use rodio::Source;
use std::{
    collections::VecDeque,
    io::{self, Read, Seek, SeekFrom},
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        mpsc::{self, Receiver, SyncSender, TryRecvError, TrySendError},
        Arc, Mutex,
    },
    thread,
    time::Duration,
};

const BLOCK: u64 = 512 * 1024;
const MAX_SONG: u64 = 256 * 1024 * 1024;
const MAX_SINGLE_RESPONSE: u64 = 32 * 1024 * 1024;
const MAX_BLOCKS: usize = 8;
const CHUNK_FRAMES: usize = 2048;
const PACKETS: usize = 48;
const NETWORK_ERROR: &str = "在线音源连接中断，请检查网络后重试";

fn bad(message: &str) -> io::Error {
    io::Error::other(message.to_owned())
}
struct RemoteFile {
    song: u64,
    url: String,
    size: u64,
    pos: u64,
    cache: VecDeque<(u64, Vec<u8>)>,
    cancel: Arc<AtomicBool>,
    failed: Arc<AtomicBool>,
}
impl RemoteFile {
    fn new(
        song: u64,
        url: String,
        cancel: Arc<AtomicBool>,
        failed: Arc<AtomicBool>,
    ) -> io::Result<Self> {
        let mut file = Self {
            song,
            url,
            size: 0,
            pos: 0,
            cache: VecDeque::new(),
            cancel,
            failed,
        };
        file.fill(0)?;
        Ok(file)
    }
    fn check(&self) -> io::Result<()> {
        if self.cancel.load(Ordering::Relaxed) {
            Err(bad("播放请求已取消"))
        } else {
            Ok(())
        }
    }
    fn fill(&mut self, start: u64) -> io::Result<()> {
        let last = if self.size == 0 {
            start + BLOCK - 1
        } else {
            (start + BLOCK - 1).min(self.size - 1)
        };
        let mut redirects = 0;
        let mut renewed = false;
        let mut retried = false;
        loop {
            self.check()?;
            let client = online::agent().map_err(|e| bad(&e))?;
            let response = client
                .get(&self.url)
                .set("Accept-Encoding", "identity")
                .set("Range", &format!("bytes={start}-{last}"))
                .call();
            let r = match response {
                Ok(r) => r,
                Err(ureq::Error::Status(401 | 403 | 404 | 410, _))
                    if !renewed && self.song != 0 =>
                {
                    renewed = true;
                    self.url = online::stream_url(self.song, true).map_err(|e| bad(&e))?;
                    continue;
                }
                Err(ureq::Error::Transport(_) | ureq::Error::Status(500 | 502 | 503 | 504, _))
                    if !retried =>
                {
                    retried = true;
                    thread::sleep(Duration::from_millis(160));
                    continue;
                }
                Err(_) => return Err(bad(NETWORK_ERROR)),
            };
            if matches!(r.status(), 301 | 302 | 303 | 307 | 308) && redirects < 3 {
                redirects += 1;
                self.url = r
                    .header("Location")
                    .and_then(|target| url::Url::parse(&self.url).ok()?.join(target).ok())
                    .and_then(|next| online::trusted_url(next.as_str()))
                    .ok_or_else(|| bad("音源重定向地址不受信任"))?;
                continue;
            }
            let (offset, expected, limit, total) = match r.status() {
                206 => {
                    let (range, bytes) = r
                        .header("Content-Range")
                        .and_then(|h| h.strip_prefix("bytes "))
                        .and_then(|s| s.split_once('/'))
                        .ok_or_else(|| bad("音源分段缺少长度"))?;
                    let (from, to) = range.split_once('-').ok_or_else(|| bad("无效音频分段"))?;
                    let parse = |s: &str| s.parse::<u64>().map_err(|_| bad("音频分段数字无效"));
                    let (from, to, size) = (parse(from)?, parse(to)?, parse(bytes)?);
                    if size == 0
                        || size > MAX_SONG
                        || from != start
                        || to > last.min(size - 1)
                        || to < from
                        || (to < last.min(size - 1) && to - from + 1 < 16 * 1024)
                    {
                        return Err(bad("音频分段范围无效"));
                    }
                    (start, Some(to - from + 1), to - from + 1, size)
                }
                200 => {
                    let size = r
                        .header("Content-Length")
                        .and_then(|n| n.parse::<u64>().ok());
                    if size.is_some_and(|n| n > MAX_SINGLE_RESPONSE) {
                        return Err(bad("音源不支持分段且超过内存缓冲上限"));
                    }
                    (0, size, MAX_SINGLE_RESPONSE, size.unwrap_or(0))
                }
                _ => return Err(bad("平台未提供完整音源")),
            };
            if self.size != 0 && total != 0 && self.size != total {
                return Err(bad("音频版本已改变，请重新播放"));
            }
            let mut input = r.into_reader().take(limit + 1);
            let mut bytes = Vec::new();
            let mut buf = [0u8; 16384];
            loop {
                self.check()?;
                let n = input.read(&mut buf).map_err(|_| bad(NETWORK_ERROR))?;
                if n == 0 {
                    break;
                }
                bytes.extend_from_slice(&buf[..n]);
            }
            let n = bytes.len() as u64;
            if n == 0 || n > limit || expected.is_some_and(|size| n != size) {
                return Err(bad("音频数据不完整"));
            }
            let size = if total > 0 { total } else { n };
            if self.size != 0 && self.size != size {
                return Err(bad("音频长度已改变，请重试"));
            }
            self.size = size;
            if n == size {
                self.cache.clear()
            }
            self.cache.push_front((offset, bytes));
            self.cache.truncate(MAX_BLOCKS);
            return Ok(());
        }
    }
}
impl symphonia::core::io::MediaSource for RemoteFile {
    fn is_seekable(&self) -> bool {
        true
    }
    fn byte_len(&self) -> Option<u64> {
        Some(self.size)
    }
}
impl Read for RemoteFile {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() || self.pos >= self.size {
            return Ok(0);
        }
        self.check()?;
        let pos = self.pos;
        let index = self
            .cache
            .iter()
            .position(|(base, b)| pos >= *base && pos - *base < b.len() as u64);
        match index {
            Some(0) => {}
            Some(k) => {
                if let Some(block) = self.cache.remove(k) {
                    self.cache.push_front(block)
                }
            }
            None => {
                // A CDN may cap a 512 KiB range to a smaller valid range.
                // Restart at the first missing byte, including after a seek.
                if let Err(e) = self.fill(pos) {
                    self.failed.store(true, Ordering::Release);
                    return Err(e);
                }
            }
        }
        let (base, data) = self.cache.front().ok_or_else(|| bad("音源缓存为空"))?;
        let start = (pos - *base) as usize;
        let rest = data.get(start..).ok_or_else(|| bad("音频位置超出范围"))?;
        let n = rest.len().min(buf.len());
        buf[..n].copy_from_slice(&rest[..n]);
        self.pos += n as u64;
        Ok(n)
    }
}
impl Seek for RemoteFile {
    fn seek(&mut self, from: SeekFrom) -> io::Result<u64> {
        self.pos = match from {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::Current(n) => self.pos.checked_add_signed(n),
            SeekFrom::End(n) => self.size.checked_add_signed(n),
        }
        .ok_or_else(|| bad("音频位置无效"))?;
        Ok(self.pos)
    }
}

#[derive(Default)]
struct Progress {
    seconds: AtomicU32,
    buffering: AtomicBool,
    error: Mutex<Option<String>>,
}
#[derive(Default, Clone)]
pub struct Clock(Arc<Progress>);
impl Clock {
    pub fn position(&self) -> f32 {
        f32::from_bits(self.0.seconds.load(Ordering::Relaxed))
    }
    fn set(&self, s: f32) {
        self.0.seconds.store(s.to_bits(), Ordering::Relaxed)
    }
    pub fn buffering(&self) -> bool {
        self.0.buffering.load(Ordering::Relaxed)
    }
    pub fn error(&self) -> Option<String> {
        self.0.error.lock().ok().and_then(|e| e.clone())
    }
}
enum Chunk {
    Samples(Vec<f32>),
    End(Option<String>),
}
struct Packet {
    epoch: u64,
    chunk: Chunk,
}
pub struct Stream {
    channels: u16,
    rate: u32,
    length: Option<Duration>,
    cancel: Arc<AtomicBool>,
    data: Receiver<Packet>,
    control: mpsc::Sender<(u64, Duration)>,
    buffer: std::vec::IntoIter<f32>,
    epoch: u64,
    frames: u64,
    channel: u16,
    padding: u16,
    done: bool,
    pub clock: Clock,
}
impl Drop for Stream {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed)
    }
}
impl Iterator for Stream {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        if self.done || self.cancel.load(Ordering::Relaxed) {
            return None;
        }
        // Silence must also consist of complete interleaved frames. A packet
        // may arrive in between two calls to the output callback.
        if self.padding != 0 {
            self.padding -= 1;
            return Some(0.);
        }
        while self.buffer.len() == 0 {
            match self.data.try_recv() {
                Ok(packet) if packet.epoch != self.epoch => continue,
                Ok(Packet {
                    chunk: Chunk::Samples(samples),
                    ..
                }) => {
                    self.clock.0.buffering.store(false, Ordering::Relaxed);
                    self.buffer = samples.into_iter();
                }
                Ok(Packet {
                    chunk: Chunk::End(error),
                    ..
                }) => {
                    self.done = true;
                    self.clock.set(self.frames as f32 / self.rate as f32);
                    self.clock.0.buffering.store(false, Ordering::Relaxed);
                    if let Ok(mut e) = self.clock.0.error.lock() {
                        *e = error
                    }
                    return None;
                }
                Err(TryRecvError::Empty) => {
                    self.clock.0.buffering.store(true, Ordering::Relaxed);
                    self.padding = self.channels.saturating_sub(1);
                    return Some(0.);
                }
                Err(TryRecvError::Disconnected) => {
                    self.done = true;
                    if let Ok(mut e) = self.clock.0.error.lock() {
                        *e = Some("音频解码线程意外退出".to_owned())
                    }
                    return None;
                }
            }
        }
        self.channel += 1;
        if self.channel == self.channels {
            self.channel = 0;
            self.frames += 1;
            if self.frames % 128 == 0 {
                self.clock.set(self.frames as f32 / self.rate as f32)
            }
        }
        self.buffer.next()
    }
}
impl Source for Stream {
    fn channels(&self) -> u16 {
        self.channels
    }
    fn sample_rate(&self) -> u32 {
        self.rate
    }
    fn current_frame_len(&self) -> Option<usize> {
        None
    }
    fn total_duration(&self) -> Option<Duration> {
        self.length
    }
    fn try_seek(&mut self, target: Duration) -> Result<(), rodio::source::SeekError> {
        let target = target.min(self.length.unwrap_or(Duration::from_secs(86_400)));
        self.epoch = self.epoch.wrapping_add(1);
        self.buffer = Vec::new().into_iter();
        self.done = false;
        self.padding = 0;
        self.frames = (target.as_secs_f64() * self.rate as f64) as u64;
        self.channel = 0;
        self.clock.set(target.as_secs_f32());
        self.clock.0.buffering.store(true, Ordering::Relaxed);
        if self.control.send((self.epoch, target)).is_err() {
            self.done = true;
        }
        Ok(())
    }
}

pub struct Prepared {
    pub stream: Stream,
    pub id: Option<u64>,
}
pub struct Job {
    rx: Receiver<Result<Prepared, String>>,
    cancel: Option<Arc<AtomicBool>>,
}
impl Job {
    pub fn start(track: Track) -> Self {
        Self::launch(move |cancel, tx| {
            if let Some(path) = &track.path {
                let file =
                    std::fs::File::open(path).map_err(|e| format!("无法打开本地音频文件：{e}"))?;
                let failed = Arc::new(AtomicBool::new(false));
                return match crate::decoder::Samples::open(file) {
                    Ok(source) => pump(None, source, track.duration, cancel, failed, tx),
                    Err(error) => {
                        if cancel.load(Ordering::Relaxed) {
                            return Ok(());
                        }
                        let source = crate::broadcast::FileSource::open(
                            path,
                            track.duration,
                            cancel.clone(),
                            error,
                        )?;
                        pump(None, source, track.duration, cancel, failed, tx)
                    }
                };
            }
            let id = online::identify_recording(&track)?;
            if cancel.load(Ordering::Relaxed) {
                return Ok(());
            }
            let url = online::stream_url(id, false)?;
            decode(id, url, track.duration, cancel, tx)
        })
    }
    fn launch(
        prepare: impl FnOnce(Arc<AtomicBool>, &SyncSender<Result<Prepared, String>>) -> Result<(), String>
            + Send
            + 'static,
    ) -> Self {
        let (tx, rx) = mpsc::sync_channel(1);
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        thread::spawn(move || {
            let result = prepare(flag, &tx);
            if let Err(e) = result {
                let _ = tx.send(Err(e));
            }
        });
        Self {
            rx,
            cancel: Some(cancel),
        }
    }
    pub fn poll(&mut self) -> Option<Result<Prepared, String>> {
        match self.rx.try_recv() {
            Ok(r) => {
                self.cancel.take();
                Some(r)
            }
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err("音频解码未完成".into())),
        }
    }
    #[cfg(test)]
    pub(crate) fn fixture(url: String) -> Self {
        Self::launch(move |stop, tx| decode(0, url, 0., stop, tx))
    }
}
impl Drop for Job {
    fn drop(&mut self) {
        if let Some(flag) = self.cancel.take() {
            flag.store(true, Ordering::Relaxed)
        }
    }
}

fn decode(
    id: u64,
    url: String,
    duration: f32,
    cancel: Arc<AtomicBool>,
    ready: &SyncSender<Result<Prepared, String>>,
) -> Result<(), String> {
    let failed = Arc::new(AtomicBool::new(false));
    let reader =
        RemoteFile::new(id, url, cancel.clone(), failed.clone()).map_err(|e| e.to_string())?;
    let decoder = crate::decoder::Samples::open(reader)?;
    pump(Some(id), decoder, duration, cancel, failed, ready)
}

/// Keep all network, disk and codec work off the output callback. The channel
/// holds at most PACKETS blocks even while paused or waiting for a crossfade.
fn pump(
    id: Option<u64>,
    mut decoder: impl Source<Item = f32>,
    duration: f32,
    cancel: Arc<AtomicBool>,
    failed: Arc<AtomicBool>,
    ready: &SyncSender<Result<Prepared, String>>,
) -> Result<(), String> {
    let channels = decoder.channels();
    let rate = decoder.sample_rate();
    if !(1..=8).contains(&channels) || !(8000..=384000).contains(&rate) {
        return Err("音源声道数或采样率无效".into());
    }
    let length = decoder
        .total_duration()
        .filter(|d| !d.is_zero() && d.as_secs() <= 86_400)
        .or_else(|| {
            (duration.is_finite() && duration > 0.)
                .then(|| Duration::from_secs_f32(duration.min(86400.)))
        });
    let (tx, rx) = mpsc::sync_channel(PACKETS);
    let (control, commands) = mpsc::channel::<(u64, Duration)>();
    let mut prepared = Some(Prepared {
        id,
        stream: Stream {
            channels,
            rate,
            length,
            cancel: cancel.clone(),
            data: rx,
            control,
            buffer: vec![].into_iter(),
            epoch: 0,
            frames: 0,
            channel: 0,
            padding: 0,
            done: false,
            clock: Clock::default(),
        },
    });
    let mut epoch = 0;
    let mut end = false;
    let mut pending = None;
    let mut frames = 0u64;
    while !cancel.load(Ordering::Relaxed) {
        if let Some((token, pos)) = commands.try_iter().last() {
            epoch = token;
            failed.store(false, Ordering::Release);
            end = decoder.try_seek(pos).is_err();
            frames = (pos.as_secs_f64() * rate as f64) as u64;
            pending = if end {
                Some(Packet {
                    epoch,
                    chunk: Chunk::End(Some("此音源不支持跳转到该位置".into())),
                })
            } else {
                None
            };
        }
        if pending.is_none() {
            if end {
                thread::sleep(Duration::from_millis(10));
                continue;
            }
            let samples: Vec<f32> = decoder
                .by_ref()
                .take(CHUNK_FRAMES * channels as usize)
                .collect();
            let chunk = if samples.is_empty() {
                if prepared.is_some() {
                    return Err("未收到可解码的音频".into());
                }
                end = true;
                let truncated =
                    length.is_some_and(|d| d.as_secs_f64() > frames as f64 / rate as f64 + 3.0);
                let error = if id.is_some() {
                    NETWORK_ERROR
                } else {
                    "本地音频意外中断，文件可能已损坏"
                };
                Chunk::End((failed.load(Ordering::Acquire) || truncated).then(|| error.to_owned()))
            } else {
                frames += samples.len() as u64 / channels as u64;
                Chunk::Samples(samples)
            };
            pending = Some(Packet { epoch, chunk });
        }
        if let Some(packet) = pending.take() {
            match tx.try_send(packet) {
                Ok(()) => {
                    if let Some(src) = prepared.take() {
                        if ready.send(Ok(src)).is_err() {
                            return Ok(());
                        }
                    }
                }
                Err(TrySendError::Full(packet)) => {
                    pending = Some(packet);
                    thread::sleep(Duration::from_millis(8))
                }
                Err(TrySendError::Disconnected(_)) => break,
            }
        }
    }
    Ok(())
}

#[cfg(test)]
pub mod test_http {
    use super::*;
    use std::{
        io::{BufRead, BufReader, Write},
        net::TcpListener,
        time::Instant,
    };

    pub struct Server {
        pub url: String,
        pub requested: Arc<Mutex<Vec<u64>>>,
        alive: Arc<AtomicBool>,
        worker: Option<thread::JoinHandle<()>>,
    }
    impl Drop for Server {
        fn drop(&mut self) {
            self.alive.store(false, Ordering::Relaxed);
            if let Some(handle) = self.worker.take() {
                let result = handle.join();
                if !thread::panicking() {
                    result.expect("test server stopped unexpectedly")
                }
            }
        }
    }
    pub fn serve(kind: &'static str) -> Server {
        serve_content(kind, Vec::new())
    }
    pub(crate) fn serve_content(kind: &'static str, segment: Vec<u8>) -> Server {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        listener.set_nonblocking(true).unwrap();
        let file = if kind == "hls" {
            "index.m3u8"
        } else {
            "silent.wav"
        };
        let url = format!("http://{}/{file}", listener.local_addr().unwrap());
        let requested = Arc::new(Mutex::new(vec![]));
        let requests = requested.clone();
        let alive = Arc::new(AtomicBool::new(true));
        let run = alive.clone();
        let worker = thread::spawn(move || {
            let len = 128 * 16000u32;
            let mut data = b"RIFF".to_vec();
            data.extend((len + 36).to_le_bytes());
            data.extend(b"WAVEfmt ");
            for word in [16u32, 65537, 8000, 16000, 1048578] {
                data.extend(word.to_le_bytes())
            }
            data.extend(b"data");
            data.extend(len.to_le_bytes());
            data.resize(len as usize + 44, 0);
            while run.load(Ordering::Relaxed) {
                let Ok((mut s, _)) = listener.accept() else {
                    thread::sleep(Duration::from_millis(3));
                    continue;
                };
                // Accepted Windows sockets inherit the listener's nonblocking
                // mode. Wait for a complete header before sending any reply.
                s.set_nonblocking(false).unwrap();
                s.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
                s.set_write_timeout(Some(Duration::from_secs(2))).unwrap();
                let reader = BufReader::new(&s);
                let mut is_segment = false;
                let mut start = 0usize;
                let mut last = data.len() - 1;
                for line in reader.lines().map_while(Result::ok) {
                    if line.is_empty() {
                        break;
                    }
                    is_segment |= line.starts_with("GET /silence.ts ");
                    if let Some((left, right)) = line
                        .to_ascii_lowercase()
                        .strip_prefix("range: bytes=")
                        .and_then(|rest| rest.split_once('-'))
                    {
                        start = left.parse().unwrap_or(0);
                        last = last.min(right.parse().unwrap_or(last));
                    }
                }
                requests.lock().unwrap().push(start as u64);
                if kind == "retry" && requests.lock().unwrap().len() == 1 {
                    let _=s.write_all(b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                    continue;
                }
                if kind == "capped" {
                    last = last.min(start.saturating_add(65_535))
                }
                if kind == "hls" {
                    let manifest=b"#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:1\n#EXT-X-MEDIA-SEQUENCE:0\n#EXTINF:1.000,\nsilence.ts\n#EXT-X-ENDLIST\n";
                    let (content, mime) = if is_segment {
                        (segment.as_slice(), "video/mp2t")
                    } else {
                        (manifest.as_slice(), "application/vnd.apple.mpegurl")
                    };
                    let _=write!(s,"HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: {mime}\r\nConnection: close\r\n\r\n",content.len());
                    let _ = s.write_all(content);
                    continue;
                }
                if kind == "redirect" {
                    let _=s.write_all(b"HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1/foo\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                    continue;
                }
                if start > last {
                    let _ = s.write_all(
                        b"HTTP/1.1 416 Range Not Satisfiable\r\nConnection: close\r\n\r\n",
                    );
                    continue;
                }
                let body = if kind == "full" {
                    data.as_slice()
                } else {
                    &data[start..=last]
                };
                if kind == "full" {
                    let _ = write!(s, "HTTP/1.1 200 OK\r\n");
                } else {
                    let reported = if kind == "bad" { start + 1 } else { start };
                    let _=write!(s,"HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {reported}-{last}/{}\r\n",data.len());
                }
                let _ = write!(
                    s,
                    "Content-Length: {}\r\nContent-Type: audio/wav\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                if kind == "slow" {
                    thread::sleep(Duration::from_millis(75))
                }
                if kind == "short" {
                    let _ = s.write_all(&body[..8]);
                } else {
                    let _ = s.write_all(body);
                }
            }
        });
        Server {
            url,
            requested,
            worker: Some(worker),
            alive,
        }
    }
    pub fn wait(job: &mut Job) -> Result<Prepared, String> {
        let deadline = Instant::now() + Duration::from_secs(8);
        loop {
            if let Some(v) = job.poll() {
                return v;
            }
            assert!(Instant::now() < deadline, "decoder timed out");
            thread::sleep(Duration::from_millis(4));
        }
    }
    #[test]
    fn a_late_packet_does_not_flip_left_and_right_or_advance_silence() {
        let (tx, rx) = mpsc::channel();
        let (control, _) = mpsc::channel();
        let mut stream = Stream {
            channels: 2,
            rate: 8000,
            length: None,
            cancel: Default::default(),
            data: rx,
            control,
            buffer: vec![].into_iter(),
            epoch: 0,
            frames: 0,
            channel: 0,
            padding: 0,
            done: false,
            clock: Clock::default(),
        };
        assert_eq!(stream.next(), Some(0.));
        tx.send(Packet {
            epoch: 0,
            chunk: Chunk::Samples(vec![0.8, -0.4]),
        })
        .unwrap();
        assert_eq!(stream.next(), Some(0.));
        assert_eq!(stream.frames, 0);
        assert_eq!(stream.next(), Some(0.8));
        assert_eq!(stream.next(), Some(-0.4));
        assert_eq!(stream.frames, 1);
        assert!(!stream.clock.buffering());
    }
    #[test]
    fn remote_wav_is_seekable_and_only_buffers_requested_ranges() {
        let server = serve("range");
        let mut src = wait(&mut Job::fixture(server.url.clone())).unwrap().stream;
        assert_eq!(src.sample_rate(), 8000);
        assert_eq!(src.channels(), 1);
        assert_eq!(src.total_duration(), Some(Duration::from_secs(128)));
        assert!(src.by_ref().take(1000).all(|x| x == 0.));
        assert!(src.clock.position() > 0.);
        src.try_seek(Duration::from_secs(96)).unwrap();
        src.try_seek(Duration::from_secs(115)).unwrap();
        let deadline = Instant::now() + Duration::from_secs(8);
        while src.clock.position() < 115.2 {
            assert!(
                src.next().is_some(),
                "stream ended early: {:?}",
                src.clock.error()
            );
            if src.clock.buffering() {
                thread::sleep(Duration::from_millis(3))
            }
            assert!(Instant::now() < deadline);
        }
        assert!(server
            .requested
            .lock()
            .unwrap()
            .iter()
            .any(|&n| n >= 3 * BLOCK));
        assert!(src.clock.error().is_none());
        let flag = src.cancel.clone();
        drop(src);
        assert!(flag.load(Ordering::Relaxed));
    }
    #[test]
    fn accepts_capped_ranges_and_retries_one_transient_server_failure() {
        let server = serve("capped");
        let mut r = RemoteFile::new(
            0,
            server.url.clone(),
            Default::default(),
            Default::default(),
        )
        .unwrap();
        r.seek(SeekFrom::Start(65_510)).unwrap();
        let mut bytes = [0xff; 80];
        r.read_exact(&mut bytes).unwrap();
        assert_eq!(bytes, [0; 80]);
        r.seek(SeekFrom::Start(983_032)).unwrap();
        r.read_exact(&mut bytes).unwrap();
        assert_eq!(*server.requested.lock().unwrap(), [0, 65_536, 983_032]);
        let retry = serve("retry");
        let _reader =
            RemoteFile::new(0, retry.url.clone(), Default::default(), Default::default()).unwrap();
        assert_eq!(*retry.requested.lock().unwrap(), [0, 0]);
    }
    #[test]
    fn complete_responses_seek_in_memory() {
        let server = serve("full");
        let mut reader = RemoteFile::new(
            0,
            server.url.clone(),
            Default::default(),
            Default::default(),
        )
        .unwrap();
        reader.seek(SeekFrom::End(-64)).unwrap();
        let mut bytes = vec![];
        reader.read_to_end(&mut bytes).unwrap();
        assert_eq!(bytes.len(), 64);
        assert_eq!(server.requested.lock().unwrap().len(), 1);
        assert!(reader.seek(SeekFrom::End(-10_000_000)).is_err());
    }
    #[test]
    fn refuses_partial_mismatch_truncation_and_untrusted_redirect() {
        for behavior in ["bad", "short", "redirect"] {
            let s = serve(behavior);
            assert!(
                wait(&mut Job::fixture(s.url.clone())).is_err(),
                "{behavior}"
            );
        }
    }
    #[test]
    fn obsolete_load_can_be_cancelled_before_first_sample() {
        let s = serve("slow");
        let job = Job::fixture(s.url.clone());
        let flag = job.cancel.clone().unwrap();
        drop(job);
        assert!(flag.load(Ordering::Acquire));
    }
}
