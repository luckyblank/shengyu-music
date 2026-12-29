//! CNR radio and the optional local format fallback share a bounded PCM
//! buffers on a worker. No network or pipe reads occur on rodio's audio thread.

use std::{
    collections::VecDeque,
    io::Read,
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, TryRecvError},
        Arc, Mutex,
    },
    thread::{self, JoinHandle},
    time::Duration,
};

pub const STATIONS: [(&str, &str, &str); 7] = [
    ("zgzs", "音乐之声", "音乐"),
    ("dszs", "都市之声", "生活"),
    ("mzzs", "民族之声", "音乐"),
    ("zhzs", "中华之声", "乡土"),
    ("szzs", "神州之声", "乡土"),
    ("xgzs", "香港之声", "乡土"),
    ("lnzs", "老年之声", "生活"),
];

const SAMPLE_RATE: u32 = 48_000;
const CHANNELS: u16 = 2;
const SAMPLES_PER_CHUNK: usize = 4096;

/// Launch the decoder without blocking on the network. Call try_prime until
/// at least one full frame is ready before replacing an active sink.
/// `open` validates the station against the static catalog before building a URL.
pub fn open(code: &str) -> Result<BroadcastSource, String> {
    open_playlist(&station_url(code)?)
}
fn station_url(code: &str) -> Result<String, String> {
    if !STATIONS.iter().any(|station| station.0 == code) {
        return Err("未知电台，请从频道列表选择。".to_owned());
    }
    // The original Electron catalog stored MusicRadio under cnr-zgzs. Keep
    // that key for playlists and favorites, but connect to the CNR-3 feed.
    let feed = if code == "zgzs" { "yyzs" } else { code };
    Ok(format!("https://ngcdn001.cnr.cn/live/{feed}/index.m3u8"))
}
fn open_playlist(url: &str) -> Result<BroadcastSource, String> {
    let mut command = Command::new(decoder_path());
    command.args([
        "-hide_banner",
        "-nostdin",
        "-loglevel",
        "error",
        "-rw_timeout",
        "15000000",
        "-reconnect",
        "1",
        "-reconnect_streamed",
        "1",
        "-reconnect_delay_max",
        "5",
        "-user_agent",
        concat!("ShengyuMusic/", env!("CARGO_PKG_VERSION")),
        "-protocol_whitelist",
        "http,https,tcp,tls,crypto",
        "-i",
        url,
    ]);
    pcm(command)
}

fn pcm(mut command: Command) -> Result<BroadcastSource, String> {
    command
        .args([
            "-map",
            "0:a:0",
            "-vn",
            "-sn",
            "-dn",
            "-ac",
            "2",
            "-ar",
            "48000",
            "-f",
            "f32le",
            "-acodec",
            "pcm_f32le",
            "pipe:1",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(if cfg!(test) {
            Stdio::inherit()
        } else {
            Stdio::null()
        });
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = command.spawn().map_err(|error| {
        format!(
            "无法启动解码器 {}。请安装 FFmpeg 或设置 FFMPEG_PATH。{error}",
            command.get_program().to_string_lossy()
        )
    })?;
    let stdout = match child.stdout.take() {
        Some(stdout) => stdout,
        None => {
            let _ = child.kill();
            let _ = child.wait();
            return Err("无法读取解码器输出。".to_owned());
        }
    };
    // Sixteen chunks cover about 0.68 s. The bounded sender prevents a paused
    // sink from allowing the subprocess to accumulate unbounded audio data.
    let (sender, receiver) = mpsc::sync_channel(16);
    let finished = Arc::new(AtomicBool::new(false));
    let stopped = Arc::new(AtomicBool::new(false));
    let decoder = Arc::new(Mutex::new(child));
    let worker_finished = Arc::clone(&finished);
    let worker_stopped = Arc::clone(&stopped);
    let worker_decoder = Arc::clone(&decoder);
    let worker = thread::Builder::new()
        .name("ffmpeg-pcm-reader".to_owned())
        .spawn(move || {
            let mut stdout = stdout;
            let mut bytes = vec![0_u8; SAMPLES_PER_CHUNK * 4];
            let mut pending = Vec::new();
            while !worker_stopped.load(Ordering::Relaxed) {
                let count = match stdout.read(&mut bytes) {
                    Ok(0) => break,
                    Ok(count) => count,
                    Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(_) => break,
                };
                pending.extend_from_slice(&bytes[..count]);
                let complete = pending.len() / 8 * 8;
                if complete == 0 {
                    continue;
                }
                let samples: Vec<f32> = pending[..complete]
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|&sample| {
                        let sample = f32::from_le_bytes(sample);
                        if sample.is_finite() {
                            sample.clamp(-1.0, 1.0)
                        } else {
                            0.0
                        }
                    })
                    .collect();
                pending.drain(..complete);
                if sender.send(samples).is_err() {
                    break;
                }
            }
            worker_finished.store(true, Ordering::Release);
            // A closed stdout can precede process exit. Reap it without relying on
            // an eventual player action, including network and decoder failures.
            if let Ok(mut child) = worker_decoder.lock() {
                let _ = child.kill();
                let _ = child.wait();
            }
        })
        .map_err(|error| {
            if let Ok(mut child) = decoder.lock() {
                let _ = child.kill();
                let _ = child.wait();
            }
            format!("无法启动音频解码线程。{error}")
        })?;
    Ok(BroadcastSource {
        receiver: Some(receiver),
        samples: VecDeque::new(),
        padding: false,
        finished,
        stopped,
        decoder,
        worker: Some(worker),
    })
}

pub(crate) fn decoder_path() -> PathBuf {
    if let Some(configured) = std::env::var_os("FFMPEG_PATH").filter(|path| !path.is_empty()) {
        return PathBuf::from(configured);
    }
    let filename = if cfg!(target_os = "windows") {
        "ffmpeg.exe"
    } else {
        "ffmpeg"
    };
    if let Ok(executable) = std::env::current_exe() {
        if let Some(directory) = executable.parent() {
            let bundled = directory.join(filename);
            if bundled.is_file() {
                return bundled;
            }
        }
    }
    PathBuf::from(filename)
}

// Only use a fixed demuxer for a known local format. In particular, a playlist
// disguised as a song must never open network URLs through the fallback.
fn demuxer(path: &std::path::Path) -> Option<&'static str> {
    Some(
        match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
            "opus" | "oga" | "ogg" => "ogg",
            "wma" => "asf",
            "webm" => "matroska",
            "ape" => "ape",
            "wv" => "wv",
            "m4a" | "mp4" => "mov",
            "aac" => "aac",
            "aif" | "aiff" => "aiff",
            "wav" | "wave" => "wav",
            _ => return None,
        },
    )
}

fn local_path(path: &std::path::Path) -> Result<PathBuf, String> {
    if !path.is_absolute() || !path.is_file() {
        return Err("本地音频文件不可用".into());
    }
    #[cfg(windows)]
    {
        // Canonicalized paths on Windows carry the verbatim drive prefix.
        // Some ffmpeg builds interpret that prefix as a remote share.
        if let Some(std::path::Component::Prefix(prefix)) = path.components().next() {
            if let std::path::Prefix::VerbatimDisk(_) = prefix.kind() {
                if let Some(s) = path.to_str().and_then(|s| s.strip_prefix(r"\\?\")) {
                    return Ok(s.into());
                }
            }
        }
    }
    Ok(path.into())
}

fn local_pcm(
    path: &std::path::Path,
    format: &str,
    pos: Duration,
) -> Result<BroadcastSource, String> {
    let mut cmd = Command::new(decoder_path());
    cmd.args([
        "-hide_banner",
        "-nostdin",
        "-loglevel",
        "error",
        "-protocol_whitelist",
        "file,pipe",
        "-f",
        format,
    ]);
    if !pos.is_zero() {
        cmd.arg("-ss").arg(format!("{:.6}", pos.as_secs_f64()));
    }
    cmd.arg("-i").arg(path);
    pcm(cmd)
}

fn probe_duration(path: &std::path::Path, format: &str) -> Option<Duration> {
    let mut executable = decoder_path();
    executable.set_file_name(if cfg!(windows) {
        "ffprobe.exe"
    } else {
        "ffprobe"
    });
    let mut command = Command::new(executable);
    command
        .args([
            "-v",
            "error",
            "-protocol_whitelist",
            "file,pipe",
            "-f",
            format,
            "-show_entries",
            "format=duration",
            "-of",
            "default=nokey=1:noprint_wrappers=1",
            "-i",
        ])
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let mut child = command.spawn().ok()?;
    let start = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(None) if start.elapsed() < Duration::from_secs(3) => {
                thread::sleep(Duration::from_millis(15))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let mut result = String::new();
    child
        .stdout
        .take()?
        .take(100)
        .read_to_string(&mut result)
        .ok()?;
    Duration::try_from_secs_f64(result.trim().parse().ok()?)
        .ok()
        .filter(|d| d.as_secs() <= 86400 && !d.is_zero())
}

/// Used exclusively on the decoder thread. It is safe to wait briefly for
/// complete samples here. The mixer receives the same seekable Stream as HTTP.
pub(crate) struct FileSource {
    source: BroadcastSource,
    path: PathBuf,
    format: &'static str,
    length: Option<Duration>,
    cancelled: Arc<AtomicBool>,
}
impl FileSource {
    pub fn open(
        path: &std::path::Path,
        duration: f32,
        cancelled: Arc<AtomicBool>,
        original_error: String,
    ) -> Result<Self, String> {
        let format = demuxer(path).ok_or(original_error)?;
        let path = local_path(path)?;
        let source = local_pcm(&path, format, Duration::ZERO)?;
        let length = Duration::try_from_secs_f32(duration)
            .ok()
            .filter(|d| !d.is_zero() && d.as_secs() <= 86400)
            .or_else(|| probe_duration(&path, format));
        Ok(Self {
            source,
            path,
            format,
            length,
            cancelled,
        })
    }
}
impl Iterator for FileSource {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        if let Some(sample) = self.source.samples.pop_front() {
            return Some(sample);
        }
        let receiver = self.source.receiver.as_ref()?;
        let start = std::time::Instant::now();
        while !self.cancelled.load(Ordering::Relaxed) && start.elapsed() < Duration::from_secs(12) {
            match receiver.recv_timeout(Duration::from_millis(50)) {
                Ok(chunk) => {
                    self.source.samples.extend(chunk);
                    return self.source.samples.pop_front();
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => return None,
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
        }
        None
    }
}
impl rodio::Source for FileSource {
    fn current_frame_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> u16 {
        CHANNELS
    }
    fn sample_rate(&self) -> u32 {
        SAMPLE_RATE
    }
    fn total_duration(&self) -> Option<Duration> {
        self.length
    }
    fn try_seek(&mut self, position: Duration) -> Result<(), rodio::source::SeekError> {
        self.source = local_pcm(&self.path, self.format, position)
            .map_err(|e| rodio::source::SeekError::Other(Box::new(std::io::Error::other(e))))?;
        Ok(())
    }
}

pub struct BroadcastSource {
    padding: bool,
    receiver: Option<Receiver<Vec<f32>>>,
    samples: VecDeque<f32>,
    finished: Arc<AtomicBool>,
    stopped: Arc<AtomicBool>,
    decoder: Arc<Mutex<Child>>,
    worker: Option<JoinHandle<()>>,
}

impl BroadcastSource {
    pub fn try_prime(&mut self) -> Result<bool, String> {
        if !self.samples.is_empty() {
            return Ok(true);
        }
        match self.receiver.as_ref().ok_or("频道已关闭")?.try_recv() {
            Ok(chunk) => {
                self.samples.extend(chunk);
                Ok(!self.samples.is_empty())
            }
            Err(TryRecvError::Empty) if !self.finished.load(Ordering::Acquire) => Ok(false),
            _ => Err("电台未返回音频，请重试或切换频道".into()),
        }
    }
}

impl Iterator for BroadcastSource {
    type Item = f32;

    fn next(&mut self) -> Option<Self::Item> {
        if self.padding {
            self.padding = false;
            return Some(0.);
        }
        if let Some(sample) = self.samples.pop_front() {
            return Some(sample);
        }
        let receiver = self.receiver.as_ref()?;
        match receiver.try_recv() {
            Ok(chunk) => {
                self.samples.extend(chunk);
                self.samples.pop_front()
            }
            Err(TryRecvError::Disconnected) => None,
            Err(TryRecvError::Empty) => {
                if self.finished.load(Ordering::Acquire) {
                    None
                } else {
                    self.padding = true;
                    Some(0.0)
                }
            }
        }
    }
}

impl rodio::Source for BroadcastSource {
    fn current_frame_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> u16 {
        CHANNELS
    }
    fn sample_rate(&self) -> u32 {
        SAMPLE_RATE
    }
    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

impl Drop for BroadcastSource {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::Relaxed);
        // Disconnect first to release a worker waiting on a full PCM channel.
        self.receiver.take();
        // Process termination and joining can involve blocking system calls.
        // Transfer ownership to a reaper so the mixer never waits on either.
        if let Some(worker) = self.worker.take() {
            let decoder = Arc::clone(&self.decoder);
            let _ = thread::Builder::new()
                .name("ffmpeg-reaper".to_owned())
                .spawn(move || {
                    if let Ok(mut child) = decoder.lock() {
                        let _ = child.kill();
                        let _ = child.wait();
                    }
                    let _ = worker.join();
                });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;
    #[test]
    fn legacy_music_radio_key_uses_music_feed_and_rejects_user_supplied_urls() {
        assert!(station_url("zgzs").unwrap().ends_with("/yyzs/index.m3u8"));
        assert!(station_url("http://127.0.0.1").is_err());
        assert!(station_url("../station").is_err());
        for (key, _, _) in STATIONS {
            assert!(station_url(key)
                .unwrap()
                .starts_with("https://ngcdn001.cnr.cn/live/"))
        }
    }
    #[test]
    #[ignore = "requires FFmpeg, uses only locally generated silent HLS"]
    fn loopback_hls_primes_decodes_and_releases_the_process() {
        let mut cmd = Command::new(decoder_path());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        let fixture = cmd
            .args([
                "-nostdin",
                "-hide_banner",
                "-loglevel",
                "error",
                "-f",
                "lavfi",
                "-i",
                "anullsrc=r=48000:cl=stereo",
                "-t",
                "1",
                "-c:a",
                "aac",
                "-f",
                "mpegts",
                "pipe:1",
            ])
            .output()
            .expect("fixture encoder");
        assert!(fixture.status.success() && !fixture.stdout.is_empty());
        let server = crate::streaming::test_http::serve_content("hls", fixture.stdout);
        let mut stream = open_playlist(&server.url).expect("radio decoder");
        let limit = Instant::now() + Duration::from_secs(12);
        while !stream.try_prime().expect("playlist and segment") {
            assert!(Instant::now() < limit, "radio never primed");
            thread::sleep(Duration::from_millis(10));
        }
        assert!(server.requested.lock().unwrap().len() >= 2);
        let samples = stream.samples.len();
        assert!(samples >= 2 && samples.is_multiple_of(2));
        assert!(stream
            .by_ref()
            .take(samples)
            .all(|x| x.is_finite() && x.abs() < 0.01));
        let child = stream.decoder.clone();
        drop(stream);
        for _ in 0..300 {
            if child.lock().unwrap().try_wait().unwrap().is_some() {
                return;
            }
            thread::sleep(Duration::from_millis(10))
        }
        panic!("FFmpeg was not reaped after the listener closed");
    }
}
