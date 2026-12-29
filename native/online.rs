//! Download catalog metadata on explicit requests. Playback is resolved against
//! the user's local collection. No media URL extraction or background uploads.
use crate::library::Track;
use serde_json::Value;
use std::time::Duration;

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

pub fn featured() -> Vec<Track> {
    [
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
        title: t.into(),
        artist: a.into(),
        album: b.into(),
        duration: d as f32,
        art: c,
        ..Default::default()
    })
    .collect()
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
fn parse(value: &Value) -> Result<Vec<Track>, String> {
    let arr = value
        .pointer("/result/tracks")
        .or_else(|| value.pointer("/result/songs"))
        .and_then(Value::as_array)
        .ok_or("没有找到匹配的歌曲")?;
    let tracks: Vec<_> = arr
        .iter()
        .take(100)
        .enumerate()
        .filter_map(|(i, v)| {
            let title = v["name"].as_str()?.trim().to_owned();
            let id = v["id"].as_u64()?;
            let artist = v["artists"]
                .as_array()?
                .iter()
                .filter_map(|a| a["name"].as_str())
                .collect::<Vec<_>>()
                .join(" / ");
            if artist.is_empty() || title.is_empty() {
                return None;
            }
            Some(Track {
                id: format!("netease-{id}"),
                title,
                artist,
                album: v["album"]["name"].as_str().unwrap_or_default().to_string(),
                duration: v["duration"].as_u64().unwrap_or(0) as f32 / 1000.,
                art: (i * 7 + 2) % 16,
                ..Default::default()
            })
        })
        .collect();
    if tracks.is_empty() {
        Err("没有找到匹配的歌曲".into())
    } else {
        Ok(tracks)
    }
}
pub fn metadata(chart: Option<usize>, query: &str) -> Result<Vec<Track>, String> {
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(15))
        .tls_connector(std::sync::Arc::new(
            native_tls::TlsConnector::new().map_err(|e| e.to_string())?,
        ))
        .build();
    let req = if let Some(i) = chart {
        agent
            .get("https://music.163.com/api/playlist/detail")
            .query("id", CHARTS[i].1)
    } else {
        agent
            .get("https://music.163.com/api/search/get/web")
            .query("type", "1")
            .query("limit", "40")
            .query("s", query)
    };
    let resp = req.call().map_err(|_| "在线目录暂不可用，请稍后重试")?;
    let value: Value =
        serde_json::from_reader(std::io::Read::take(resp.into_reader(), 8 * 1024 * 1024))
            .map_err(|_| "目录返回格式有误")?;
    parse(&value)
}
#[cfg(test)]
mod tests {
    use super::*;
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
}
