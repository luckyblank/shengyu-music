//! Service metadata, rights checks, and expiring in-memory playback grants.
//! URLs are supplied by the service and are never stored in the user's profile.
use crate::library::Track;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    io::Read,
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};

pub const CHARTS: [(&str, &str); 10] = [
    ("飙升榜", "19723756"),
    ("新歌榜", "3779629"),
    ("热歌榜", "3778678"),
    ("原创榜", "2884035"),
    ("中文说唱榜", "991319590"),
    ("电音榜", "1978921795"),
    ("国风榜", "5059642708"),
    ("ACG榜", "71385702"),
    ("摇滚榜", "5059633707"),
    ("古典榜", "71384707"),
];

// Hand-selected Mandarin tracks from the late-December 2026 Douyin and
// QQ Music Douyin charts. Only descriptive metadata is shipped. Append new
// entries instead of reordering: likes and playlists refer to these IDs.
const DOUYIN: &[(&str, &str, &str, u32, usize)] = &[
    ("春风吹", "方大同", "Soulboy", 201, 6),
    ("冬叶", "刘思鉴", "冬叶", 184, 0),
    ("他只是经过", "h3R3 / 高旭", "他只是经过", 215, 2),
    ("我不难过", "李荣浩", "我不难过", 298, 15),
    ("失眠了", "吴琳珂Moske", "吴琳珂", 254, 16),
    ("解药", "项睿娴", "解药", 175, 9),
    ("我说想见你", "Fozik佛子克", "我说想见你", 210, 3),
    ("小夜晚", "回春丹 / 盘尼西林", "小夜晚", 204, 7),
    ("读心术", "卓文萱", "幸福氧气", 260, 12),
    ("独白", "单依纯", "独白", 294, 14),
    ("生如歌", "周深", "生如歌", 264, 5),
    (
        "你知道天空有多蓝",
        "椅子乐团 The Chairs",
        "爱的对白",
        237,
        10,
    ),
    ("该怎么写我", "程响", "该怎么写我", 229, 1),
    ("远去的列车", "徐化文（四熹丸子）", "远去的列车", 240, 17),
    ("爱像被风吹散的雪", "戎大姨", "爱像被风吹散的雪", 183, 18),
    ("人无再少年", "半吨兄弟", "人无再少年", 221, 19),
];

pub fn douyin_ids() -> Vec<String> {
    (0..DOUYIN.len())
        .map(|n| format!("editor-douyin-{n}"))
        .collect()
}

pub fn featured() -> Vec<Track> {
    let mut tracks: Vec<_> = [
        ("水星记", "郭顶", "飞行器的执行周期", 325, 16),
        ("平凡之路", "朴树", "猎户星座", 301, 13),
        ("奇妙能力歌", "陈粒", "如也", 255, 6),
        ("蓝莲花", "许巍", "时光·漫步", 270, 0),
        ("云烟成雨", "房东的猫", "云烟成雨", 240, 10),
        ("像我这样的人", "毛不易", "平凡的一天", 207, 7),
        ("我记得", "赵雷", "署前街少年", 329, 2),
        ("小半", "陈粒", "小梦大半", 297, 1),
        ("花海", "周杰伦", "魔杰座", 264, 3),
        ("夏夜晚风", "伍佰 & China Blue", "爱情的尽头", 216, 15),
        ("慢慢喜欢你", "莫文蔚", "我们在中场相遇", 221, 11),
        ("海阔天空", "Beyond", "乐与怒", 326, 5),
        ("凄美地", "郭顶", "飞行器的执行周期", 250, 16),
        ("保留", "郭顶", "飞行器的执行周期", 270, 16),
        ("我们俩", "郭顶", "微微", 194, 12),
        ("在云端", "郭顶", "飞行器的执行周期", 244, 16),
    ]
    .iter()
    .enumerate()
    .map(|(i, &(t, a, b, d, c))| Track {
        id: format!("editor-{i}"),
        catalog_only: true,
        title: t.into(),
        artist: a.into(),
        album: b.into(),
        duration: d as f32,
        art: c,
        ..Default::default()
    })
    .collect();
    tracks.extend(douyin_ids().into_iter().zip(DOUYIN).map(
        |(id, &(name, artist, album, duration, art))| Track {
            id,
            title: name.into(),
            artist: artist.into(),
            album: album.into(),
            duration: duration as f32,
            art,
            catalog_only: true,
            ..Default::default()
        },
    ));
    tracks
}

/// The six original example texts stored by the Electron project, in milliseconds.
pub fn demo_lyrics(id: usize) -> Vec<(f32, String)> {
    static LINES: std::sync::OnceLock<Vec<Vec<(u32, String)>>> = std::sync::OnceLock::new();
    LINES
        .get_or_init(|| {
            serde_json::from_str(include_str!("demo_lyrics.json")).expect("valid demo lyrics")
        })
        .get(id)
        .into_iter()
        .flatten()
        .map(|(ms, t)| (*ms as f32 / 1000., t.clone()))
        .collect()
}

pub fn demos() -> Vec<Track> {
    [
        ("夜航西飞", "林屿", "城市留声", 224, 2),
        ("蓝色时刻", "Northbound", "After Five", 198, 0),
        ("晚风来信", "岛屿邮差", "风经过的地方", 256, 13),
        ("慢速公路", "向野", "公路以北", 239, 15),
        ("未寄出的诗", "许冬眠", "留白", 215, 6),
        ("灯塔失眠夜", "白昼梦游", "凌晨四点半", 274, 5),
    ]
    .iter()
    .enumerate()
    .map(|(i, &(t, a, b, d, c))| Track {
        id: (i + 1).to_string(),
        title: t.into(),
        artist: a.into(),
        album: b.into(),
        duration: d as f32,
        art: c,
        demo: Some(i),
        ..Default::default()
    })
    .collect()
}

const API: &str = "https://music.163.com/api";
const MAX_JSON: u64 = 8 * 1024 * 1024;
const CHART_TTL: i64 = 600;
const GRANT_TTL: Duration = Duration::from_secs(480);
pub const LIMIT: usize = 40;
pub const RESTRICTED: &str = "平台暂未向当前用户开放完整音源，可使用自己的本地音频";

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Snapshot {
    pub at: i64,
    pub ids: Vec<String>,
    pub previous: Vec<String>,
    pub skipped: usize,
    pub label: String,
}
impl Snapshot {
    pub fn fresh(&self, now: i64) -> bool {
        !self.ids.is_empty() && (0..CHART_TTL).contains(&(now.saturating_sub(self.at)))
    }
    pub fn movement(&self, id: &str) -> Option<i32> {
        let old = self.previous.iter().position(|key| key == id)?;
        let new = self.ids.iter().position(|key| key == id)?;
        Some(old as i32 - new as i32)
    }
    pub fn climbers(&self) -> Vec<(String, i32)> {
        let previous: HashMap<_, _> = self
            .previous
            .iter()
            .enumerate()
            .map(|(i, id)| (id, i))
            .collect();
        let mut rising: Vec<_> = self
            .ids
            .iter()
            .enumerate()
            .filter_map(|(i, id)| {
                let rise = *previous.get(id)? as i32 - i as i32;
                (rise > 0).then(|| (id.clone(), rise))
            })
            .collect();
        rising.sort_by_key(|(_, rise)| std::cmp::Reverse(*rise));
        rising.truncate(5);
        rising
    }
    pub fn update(&mut self, at: i64, ids: Vec<String>, skipped: usize, label: String) {
        use chrono::{Local, TimeZone};
        let day = |stamp| {
            Local
                .timestamp_opt(stamp, 0)
                .single()
                .map(|d| d.date_naive())
        };
        if day(at) != day(self.at) {
            self.previous = std::mem::take(&mut self.ids)
        }
        self.at = at;
        self.ids = ids;
        self.skipped = skipped;
        self.label = label;
    }
}
#[derive(Default)]
pub struct Catalog {
    pub tracks: Vec<Track>,
    pub skipped: usize,
    pub label: String,
    pub restricted: Vec<u64>,
    pub checked: bool,
}

pub fn agent() -> Result<ureq::Agent, String> {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    if let Some(client) = AGENT.get() {
        return Ok(client.clone());
    }
    let tls = native_tls::TlsConnector::new().map_err(|_| "无法初始化系统 TLS")?;
    let client = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(7))
        .timeout_read(Duration::from_secs(12))
        .timeout(Duration::from_secs(18))
        .redirects(0)
        .tls_connector(std::sync::Arc::new(tls))
        .user_agent(concat!("ShengyuMusic/", env!("CARGO_PKG_VERSION")))
        .build();
    Ok(AGENT.get_or_init(|| client).clone())
}
// Search, the recording resolver and lyric matching share a search endpoint.
// A "play all" attempt must not multiply requests while it is throttled.
const RATE_LIMITED: &str = "音乐服务请求频繁，已暂停此类请求，请稍后重试";
#[derive(Default)]
struct RateLimits(Mutex<HashMap<&'static str, Instant>>);
impl RateLimits {
    fn check(&self, path: &str, now: Instant) -> Result<(), String> {
        if self
            .0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(path)
            .is_some_and(|&until| now < until)
        {
            return Err(RATE_LIMITED.into());
        }
        Ok(())
    }

    fn pause(&self, path: &'static str, now: Instant, seconds: Option<u64>) -> String {
        let until = now + Duration::from_secs(seconds.unwrap_or(90).clamp(1, 86400));
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .entry(path)
            .and_modify(|t| *t = (*t).max(until))
            .or_insert(until);
        RATE_LIMITED.into()
    }

    fn validate(&self, path: &'static str, now: Instant, value: &Value) -> Result<(), String> {
        let code = value["code"].as_i64().unwrap_or(200);
        match code {
            200 => Ok(()),
            429 => Err(self.pause(path, now, None)),
            405 if ["message", "msg"]
                .iter()
                .any(|k| value[k].as_str().is_some_and(|s| s.contains("频繁"))) =>
            {
                Err(self.pause(path, now, None))
            }
            _ => Err(format!("音乐服务未能处理请求（{code}）")),
        }
    }
}

fn api(path: &'static str, params: &[(&str, &str)]) -> Result<Value, String> {
    static LIMITS: OnceLock<RateLimits> = OnceLock::new();
    let limits = LIMITS.get_or_init(RateLimits::default);
    limits.check(path, Instant::now())?;
    let mut r = agent()?.get(&format!("{API}/{path}"));
    for &(k, v) in params {
        r = r.query(k, v)
    }
    let resp = r.call().map_err(|e| match e {
        ureq::Error::Status(429, response) => limits.pause(
            path,
            Instant::now(),
            response.header("Retry-After").and_then(|v| v.parse().ok()),
        ),
        ureq::Error::Status(n, _) => format!("音乐服务暂不可用（{n}）"),
        _ => "连接音乐服务失败，请检查网络后重试".to_owned(),
    })?;
    if resp.status() != 200 {
        return Err("音乐服务重定向异常".into());
    }
    let value: Value = serde_json::from_reader(resp.into_reader().take(MAX_JSON))
        .map_err(|_| "在线服务返回格式有误")?;
    limits.validate(path, Instant::now(), &value)?;
    Ok(value)
}
pub fn trusted_url(raw: &str) -> Option<String> {
    let mut url = url::Url::parse(raw).ok()?;
    let host = url.host_str()?;
    if !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
        || !(host.ends_with(".music.126.net") || host.ends_with(".music.163.com"))
    {
        return None;
    }
    url.set_scheme("https").ok()?;
    url.set_fragment(None);
    Some(url.to_string())
}
pub fn artwork_url(raw: &str) -> Option<String> {
    let mut url = url::Url::parse(&trusted_url(raw)?).ok()?;
    url.set_query(None);
    Some(url.to_string())
}
pub fn provider_id(id: &str) -> Option<u64> {
    id.strip_prefix("netease-")
        .filter(|x| x.len() <= 20 && x.bytes().all(|b| b.is_ascii_digit()))?
        .parse()
        .ok()
        .filter(|x| *x > 0)
}
pub fn song_id(t: &Track) -> Option<u64> {
    provider_id(&t.id).or_else(|| t.service_id.filter(|n| *n > 0))
}
pub fn online(t: &Track) -> bool {
    t.path.is_none() && t.demo.is_none() && (song_id(t).is_some() || t.id.starts_with("editor-"))
}
fn cut(s: &str) -> String {
    s.trim().chars().take(200).collect()
}
fn parse(value: &Value) -> Result<Vec<Track>, String> {
    let items = value
        .pointer("/result/tracks")
        .or_else(|| value.pointer("/result/songs"))
        .or_else(|| value.pointer("/playlist/tracks"))
        .and_then(Value::as_array)
        .ok_or("没有找到匹配的歌曲")?;
    let mut seen = HashSet::new();
    let mut tracks = vec![];
    for v in items.iter().take(150) {
        let Some(id) = v["id"].as_u64().filter(|&n| n > 0) else {
            continue;
        };
        let title = cut(v["name"].as_str().unwrap_or_default());
        let artist = v
            .get("artists")
            .or_else(|| v.get("ar"))
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|a| a["name"].as_str())
            .map(cut)
            .take(8)
            .collect::<Vec<_>>()
            .join(" / ");
        if title.is_empty() || artist.trim().is_empty() || !seen.insert(id) {
            continue;
        }
        let album = v.get("album").unwrap_or(&v["al"]);
        tracks.push(Track {
            id: format!("netease-{id}"),
            title,
            artist,
            catalog_only: true,
            album: cut(album["name"].as_str().unwrap_or_default()),
            duration: (v.get("duration").unwrap_or(&v["dt"]).as_u64().unwrap_or(0) as f32 / 1000.)
                .min(86_400.),
            popularity: v["pop"].as_u64().unwrap_or(0).min(100) as u8,
            artwork: artwork_url(album["picUrl"].as_str().unwrap_or("")).unwrap_or_default(),
            art: (id % 16) as usize,
            added: chrono::Local::now().timestamp(),
            ..Track::default()
        });
    }
    if tracks.is_empty() {
        Err("没有找到匹配的歌曲".into())
    } else {
        Ok(tracks)
    }
}
pub fn search(query: &str, limit: usize) -> Result<Vec<Track>, String> {
    let query = cut(query);
    if query.is_empty() {
        return Err("请先填写关键词".into());
    }
    let raw = api(
        "search/get/web",
        &[
            ("s", &query),
            ("type", "1"),
            ("limit", &limit.clamp(1, 40).to_string()),
        ],
    )?;
    parse(&raw)
}

#[derive(Clone)]
struct Grant {
    url: String,
    until: Instant,
}
type Grants = HashMap<u64, Grant>;
fn grants() -> &'static Mutex<Grants> {
    static CACHE: OnceLock<Mutex<Grants>> = OnceLock::new();
    CACHE.get_or_init(Default::default)
}
fn allowed(item: &Value) -> bool {
    item["code"].as_i64() == Some(200)
        && item["freeTrialInfo"].is_null()
        && item["trialMode"].as_i64().unwrap_or(0) == 0
        && !matches!(item["fee"].as_i64(), Some(1 | 4))
}
fn parse_grants(v: &Value, ids: &[u64]) -> Result<Grants, String> {
    let items = v["data"].as_array().ok_or("平台未返回播放权限信息")?;
    let mut granted = Grants::new();
    for item in items {
        let Some(id) = item["id"].as_u64().filter(|i| ids.contains(i)) else {
            continue;
        };
        if !allowed(item) {
            continue;
        }
        let Some(url) = item["url"].as_str().and_then(trusted_url) else {
            continue;
        };
        let ttl = item["expi"]
            .as_u64()
            .map(|n| Duration::from_secs(n.saturating_sub(10)))
            .unwrap_or(GRANT_TTL)
            .min(GRANT_TTL);
        if ttl.is_zero() {
            continue;
        }
        granted.insert(
            id,
            Grant {
                url,
                until: Instant::now() + ttl,
            },
        );
    }
    Ok(granted)
}
fn request_grants(ids: &[u64]) -> Result<Grants, String> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let numbers = serde_json::to_string(ids).map_err(|_| "无效曲目编号")?;
    let json = api(
        "song/enhance/player/url",
        &[("ids", &numbers), ("br", "320000")],
    )?;
    let valid = parse_grants(&json, ids)?;
    if let Ok(mut c) = grants().lock() {
        c.retain(|id, g| g.until > Instant::now() && !ids.contains(id));
        if c.len() + valid.len() > 512 {
            c.clear()
        }
        c.extend(valid.clone());
    }
    Ok(valid)
}
pub(crate) fn identify_recording(track: &Track) -> Result<u64, String> {
    if let Some(id) = song_id(track) {
        return Ok(id);
    }
    let matches = crate::lyrics::candidates(track)?;
    let ids: Vec<_> = matches.iter().filter_map(song_id).take(6).collect();
    if ids.is_empty() {
        return Err("未找到相同歌手和版本，请在搜索中选择录音版本".into());
    }
    if ids.len() == 1 {
        return Ok(ids[0]);
    }
    let granted = request_grants(&ids)?;
    ids.into_iter()
        .find(|id| granted.contains_key(id))
        .ok_or_else(|| RESTRICTED.to_owned())
}
pub(crate) fn stream_url(id: u64, refresh: bool) -> Result<String, String> {
    if !refresh {
        if let Ok(cache) = grants().lock() {
            if let Some(g) = cache.get(&id).filter(|g| g.until > Instant::now()) {
                return Ok(g.url.clone());
            }
        }
    }
    request_grants(&[id])?
        .remove(&id)
        .map(|g| g.url)
        .ok_or_else(|| RESTRICTED.to_owned())
}
fn playable(tracks: Vec<Track>, granted: &Grants, chart: bool) -> Catalog {
    let mut out = Catalog {
        checked: true,
        ..Default::default()
    };
    for t in tracks {
        let Some(id) = song_id(&t) else { continue };
        if !granted.contains_key(&id) {
            out.skipped += 1;
            out.restricted.push(id);
            if chart {
                continue;
            }
        }
        if !chart || out.tracks.len() < LIMIT {
            out.tracks.push(t)
        }
    }
    out
}
pub fn catalog(chart: Option<usize>, q: &str) -> Result<Catalog, String> {
    let (tracks, label) = if let Some(n) = chart {
        let (_, id) = CHARTS.get(n).ok_or("找不到所选榜单")?;
        let json = api("playlist/detail", &[("id", id)])?;
        let label = cut(json
            .pointer("/result/updateFrequency")
            .and_then(Value::as_str)
            .unwrap_or(""));
        (parse(&json)?, label)
    } else {
        (search(q, 40)?, String::new())
    };
    let ids: Vec<_> = tracks.iter().filter_map(song_id).collect();
    match request_grants(&ids) {
        Ok(grants) => {
            let mut c = playable(tracks, &grants, chart.is_some());
            c.label = label;
            if chart.is_some() && c.tracks.is_empty() {
                return Err(format!(
                    "当前榜单没有获准播放的曲目，已过滤 {} 首",
                    c.skipped
                ));
            }
            Ok(c)
        }
        Err(e) if chart.is_some() => Err(e),
        Err(_) => Ok(Catalog {
            tracks,
            ..Default::default()
        }),
    }
}
pub fn lyric_text(id: u64, duration: f32) -> Result<String, String> {
    let json = api(
        "song/lyric",
        &[
            ("id", &id.to_string()),
            ("lv", "1"),
            ("kv", "1"),
            ("tv", "-1"),
        ],
    )?;
    extract_lyrics(&json, duration)
}
fn extract_lyrics(json: &Value, duration: f32) -> Result<String, String> {
    const MISSING: &str = "此版本暂无同步歌词";
    if json["nolyric"] == true || json["uncollected"] == true {
        return Err(MISSING.into());
    }
    let text = json
        .pointer("/lrc/lyric")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim();
    if text.is_empty() || text.len() > 1024 * 1024 {
        return Err(MISSING.into());
    }
    let rows = crate::library::parse_lrc(text);
    if !rows.iter().any(|(at, text)| {
        (duration <= 0. || *at <= duration + 1.)
            && !matches!(
                text.trim(),
                "纯音乐，请欣赏"
                    | "纯音乐,请欣赏"
                    | "暂无歌词"
                    | "此歌曲为没有填词的纯音乐，请您欣赏"
            )
    }) {
        return Err(MISSING.into());
    }
    Ok(text.to_owned())
}

pub fn cover(t: &Track, dir: &std::path::Path) -> Option<std::path::PathBuf> {
    let url = if let Some(url) = trusted_url(&t.artwork) {
        url
    } else {
        let id = song_id(t)?;
        let payload = api("song/detail", &[("ids", &format!("[{id}]"))]).ok()?;
        let song = payload["songs"]
            .as_array()?
            .iter()
            .find(|s| s["id"].as_u64() == Some(id))?;
        trusted_url(song.pointer("/album/picUrl")?.as_str()?)?
    };
    let r = agent()
        .ok()?
        .get(&url)
        .query("param", "480y480")
        .call()
        .ok()?;
    if r.status() != 200 {
        return None;
    }
    let mut bytes = vec![];
    r.into_reader()
        .take(5 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() > 5 * 1024 * 1024 {
        return None;
    }
    crate::library::cache_picture(dir, &bytes)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn service_throttling_pauses_only_the_affected_route() {
        let now = Instant::now();
        let limits = RateLimits::default();
        let search = "search/get/web";
        let rejected = serde_json::json!({"code":405,"message":"操作频繁，请稍候再试"});
        assert_eq!(
            limits.validate(search, now, &rejected).unwrap_err(),
            RATE_LIMITED
        );
        assert!(limits.check(search, now + Duration::from_secs(60)).is_err());
        assert!(limits.check("playlist/detail", now).is_ok());
        limits.pause(search, now, Some(120));
        limits.pause(search, now, Some(1));
        assert!(limits
            .check(search, now + Duration::from_secs(119))
            .is_err());
        assert!(limits.check(search, now + Duration::from_secs(120)).is_ok());
        let other = serde_json::json!({"code":405,"msg":"其他错误"});
        assert_ne!(
            limits.validate("other", now, &other).unwrap_err(),
            RATE_LIMITED
        );
        assert!(limits.check("other", now).is_ok());
    }

    #[test]
    fn demo_lyrics_use_seconds_and_match_the_six_local_examples() {
        for (i, song) in demos().iter().enumerate() {
            let lines = demo_lyrics(i);
            assert!(lines.len() >= 8);
            assert!(lines[0].1.contains(&song.title));
            assert!(lines.windows(2).all(|w| w[0].0 < w[1].0));
            assert!(lines.last().unwrap().0 < song.duration);
        }
        assert!(demo_lyrics(6).is_empty());
    }
    #[test]
    fn catalog_only() {
        let list=parse(&serde_json::json!({"result":{"tracks":[{"id":27,"name":"林","artists":[{"name":"海"}],"duration":27700},{}]}})).unwrap();
        assert_eq!(list.len(), 1);
        assert!(list[0].path.is_none() && list[0].demo.is_none());
        assert_eq!(list[0].duration, 27.7);
    }
    #[test]
    fn bad_data() {
        assert!(parse(&Value::Null).is_err());
    }

    #[test]
    fn rejects_substituted_streams_previews_and_cross_host_redirects() {
        let input = serde_json::json!({"data":[
            {"id":10,"code":200,"url":"http://m1.music.126.net/signed?a=b"},
            {"id":11,"code":200,"url":"https://m1.music.126.net/preview","freeTrialInfo":{"start":0}},
            {"id":12,"code":200,"url":null},{"id":13,"code":403,"url":"https://m1.music.126.net/blocked"},
            {"id":14,"code":200,"url":"https://fake.music.126.net.invalid/bad"},
            {"id":15,"code":200,"url":"file:///tmp/secret"},{"id":16,"code":200,"url":"https://m1.music.126.net/vip","fee":1},
            {"id":17,"code":200,"url":"https://m1.music.126.net/wrong"},
            {"id":18,"code":200,"url":"https://m1.music.126.net/expired","expi":3}
        ]});
        let grants = parse_grants(&input, &[10, 11, 12, 13, 14, 15, 16, 18]).unwrap();
        assert_eq!(grants.len(), 1);
        assert!(grants[&10].url.starts_with("https://"));
        assert_eq!(provider_id("netease-12?x=y"), None);
        assert!(trusted_url("https://user@p1.music.126.net/x").is_none());
        let tracks: Vec<_> = (10..17)
            .map(|i| Track {
                id: format!("netease-{i}"),
                ..Default::default()
            })
            .collect();
        let chart = playable(tracks.clone(), &grants, true);
        assert_eq!((chart.tracks.len(), chart.skipped), (1, 6));
        assert_eq!(playable(tracks, &grants, false).tracks.len(), 7);
    }
    #[test]
    #[ignore = "uses system output and a local HTTP origin containing only digital silence"]
    fn selected_catalog_recording_uses_its_grant_and_never_stores_a_stream_link() {
        use crate::{library::State, model::Music, streaming::test_http};
        let server = test_http::serve("retry");
        let id = u64::MAX - 1;
        let catalog = parse(
            &serde_json::json!({"result":{"songs":[{"id":id,"name":"静音录音",
            "ar":[{"name":"测试歌手"}],"dt":128000,"al":{"name":"测试专辑"}}]}}),
        )
        .unwrap();
        // In this test process, the temporary URL is the local silent fixture.
        let mut allowed = Grants::new();
        allowed.insert(
            id,
            Grant {
                url: server.url.clone(),
                until: Instant::now() + Duration::from_secs(40),
            },
        );
        let tracks = playable(catalog, &allowed, true).tracks;
        let key = tracks[0].id.clone();
        grants().lock().unwrap().extend(allowed);
        let mut app = Music::from_state(
            State {
                tracks,
                auto_lyrics: false,
                private: true,
                ..Default::default()
            },
            None,
        );
        app.list_at(vec![key.clone()], 0, 40.);
        assert_eq!(app.playback.loading(), Some(key.as_str()));
        let deadline = Instant::now() + Duration::from_secs(12);
        while app.position() < 40.1 {
            app.tick_playback();
            assert!(app.playback.failed.is_none(), "{:?}", app.playback.failed);
            assert!(Instant::now() < deadline, "no confirmed samples");
            std::thread::sleep(Duration::from_millis(10));
        }
        grants().lock().unwrap().remove(&id);
        assert!(server.requested.lock().unwrap().len() >= 2);
        assert_eq!(app.current().id, key);
        assert_eq!(app.current().service_id, Some(id));
        assert!(app.playback.checked(&key));
        assert!(app.s.log.is_empty() && app.s.recent.is_empty());
        assert!(!serde_json::to_string(&app.s).unwrap().contains(&server.url));
        app.stop()
    }

    #[test]
    fn missing_lyrics_and_out_of_track_placeholders_are_not_matches() {
        for value in [
            serde_json::json!({"nolyric":true,"lrc":{"lyric":"[00:00]测试"}}),
            serde_json::json!({"uncollected":true}),
            serde_json::json!({"lrc":{"lyric":"[99:00]占位"}}),
            serde_json::json!({"lrc":{"lyric":"[00:00]纯音乐，请欣赏"}}),
            serde_json::json!({"lrc":{"lyric":"无时间戳"}}),
        ] {
            assert!(extract_lyrics(&value, 12.).is_err())
        }
        assert_eq!(
            extract_lyrics(&serde_json::json!({"lrc":{"lyric":"[00:01.00]测试"}}), 12.).unwrap(),
            "[00:01.00]测试"
        )
    }
    #[test]
    fn trending_songs_exclude_new_entries_and_use_actual_rank_changes() {
        let mut chart = Snapshot {
            ids: ["f", "d", "e", "new", "c", "b"].map(String::from).to_vec(),
            ..Default::default()
        };
        assert!(chart.climbers().is_empty());
        chart.previous = ["a", "b", "c", "d", "e", "f"].map(String::from).to_vec();
        assert_eq!(
            chart.climbers(),
            [("f".into(), 5), ("d".into(), 2), ("e".into(), 2)]
        );
    }
    #[test]
    fn trend_uses_previous_day_not_the_previous_refresh() {
        let mut b = Snapshot::default();
        let at = chrono::Local::now().timestamp();
        b.update(at, vec!["a".into(), "b".into()], 2, String::new());
        assert!(b.fresh(at + 10));
        assert!(!b.fresh(at + 800));
        assert!(b.movement("a").is_none());
        b.update(at + 90000, vec!["b".into(), "a".into()], 0, String::new());
        assert_eq!(b.movement("b"), Some(1));
        b.update(
            at + 90000,
            vec!["x".into(), "b".into(), "a".into()],
            0,
            String::new(),
        );
        assert_eq!(b.movement("a"), Some(-2));
    }
}

/// Opt-in connectivity probe. Only JSON metadata and availability counts are
/// inspected. Never opens a playable URL, writes a profile or starts a decoder.
#[cfg(test)]
#[test]
#[ignore = "requires SHENGYU_LIVE_CATALOG=1"]
fn live_metadata_only() {
    if std::env::var("SHENGYU_LIVE_CATALOG").as_deref() != Ok("1") {
        return;
    }
    let found = search("中国音乐", 4).expect("search metadata");
    assert!(!found.is_empty());
    let raw = api("playlist/detail", &[("id", CHARTS[0].1)]).expect("chart metadata");
    let songs = parse(&raw).unwrap();
    let ids: Vec<_> = songs.iter().filter_map(song_id).collect();
    let granted = request_grants(&ids).expect("availability metadata");
    eprintln!(
        "catalog search={} chart={} eligible={}",
        found.len(),
        ids.len(),
        granted.len()
    );
    assert!(!granted.is_empty() && granted.len() <= ids.len());
}
