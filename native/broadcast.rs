//! Streaming CNR radio. FFmpeg decodes the public HLS stream into bounded PCM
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

/// Starts a decoder immediately and yields silence until its first PCM arrives.
/// The caller can append this source directly to an existing rodio sink.
/// `open` validates the station against the static catalog before building a URL.
pub fn open(code: &str) -> Result<impl rodio::Source<Item = f32> + Send + 'static, String> {
    if !STATIONS.iter().any(|station| station.0 == code) {
        return Err("未知电台，请从频道列表选择。".to_owned());
    }
    let executable = decoder_path();
    let url = format!("http://ngcdn001.cnr.cn/live/{code}/index.m3u8");
    let mut command = Command::new(&executable);
    command
        .args([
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
            "ShengyuMusic/2.0",
            "-protocol_whitelist",
            "http,https,tcp,tls,crypto",
            "-i",
            &url,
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
        .stderr(Stdio::null());
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = command.spawn().map_err(|error| {
        format!(
            "无法启动电台解码器 {}。请安装 FFmpeg 或设置 FFMPEG_PATH。{error}",
            executable.display()
        )
    })?;
    let stdout = match child.stdout.take() {
        Some(stdout) => stdout,
        None => {
            let _ = child.kill();
            let _ = child.wait();
            return Err("无法读取电台解码器输出。".to_owned());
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
        .name("cnr-pcm-reader".to_owned())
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
                let complete = pending.len() / 4 * 4;
                if complete == 0 {
                    continue;
                }
                let samples: Vec<f32> = pending[..complete]
                    .chunks_exact(4)
                    .map(|sample| {
                        let sample = f32::from_le_bytes(sample.try_into().unwrap_or([0; 4]));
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
            format!("无法启动电台解码线程。{error}")
        })?;
    Ok(BroadcastSource {
        receiver: Some(receiver),
        samples: VecDeque::new(),
        finished,
        stopped,
        decoder,
        worker: Some(worker),
    })
}

fn decoder_path() -> PathBuf {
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

struct BroadcastSource {
    receiver: Option<Receiver<Vec<f32>>>,
    samples: VecDeque<f32>,
    finished: Arc<AtomicBool>,
    stopped: Arc<AtomicBool>,
    decoder: Arc<Mutex<Child>>,
    worker: Option<JoinHandle<()>>,
}

impl Iterator for BroadcastSource {
    type Item = f32;

    fn next(&mut self) -> Option<Self::Item> {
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
                .name("cnr-reaper".to_owned())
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
