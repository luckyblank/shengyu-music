//! Reconcile the local library without discarding playlists when a drive is offline.
use crate::{library, model::Music};
use std::{
    path::PathBuf,
    sync::mpsc::{channel, Receiver, TryRecvError},
};
struct Check {
    id: String,
    path: PathBuf,
    present: bool,
    lyrics: Option<PathBuf>,
}
pub struct CheckJob(Receiver<Vec<Check>>);
impl Music {
    pub fn verify_files(&mut self) {
        if self.checks.is_some() {
            return;
        }
        let paths: Vec<_> = self
            .s
            .tracks
            .iter()
            .filter_map(|t| {
                let path = t.path.clone()?;
                let disabled = self
                    .s
                    .lyrics_preferences
                    .get(&t.id)
                    .is_some_and(|p| p.disabled);
                Some((t.id.clone(), path, t.lyrics.clone(), disabled))
            })
            .collect();
        if paths.is_empty() {
            return;
        }
        let (tx, rx) = channel();
        self.checks = Some(CheckJob(rx));
        std::thread::spawn(move || {
            let results = paths
                .into_iter()
                .map(|(id, path, binding, disabled)| {
                    let present = path.is_file();
                    let lyrics = if present
                        && !disabled
                        && binding.as_ref().is_none_or(|path| !path.is_file())
                    {
                        library::sidecar(&path)
                    } else {
                        None
                    };
                    Check {
                        id,
                        path,
                        present,
                        lyrics,
                    }
                })
                .collect();
            let _ = tx.send(results);
        });
    }
    pub fn poll_files(&mut self) {
        let Some(checks) = self.checks.take() else {
            return;
        };
        let entries = match checks.0.try_recv() {
            Ok(entries) => entries,
            Err(TryRecvError::Empty) => {
                self.checks = Some(checks);
                return;
            }
            Err(_) => {
                self.notify("音频文件检查中断");
                return;
            }
        };
        let mut recovered = 0;
        let mut missing = 0;
        let mut refresh = false;
        for item in entries {
            let Some(&i) = self.index.get(&item.id) else {
                continue;
            };
            let Some(t) = self
                .s
                .tracks
                .get_mut(i)
                .filter(|t| t.path.as_ref() == Some(&item.path))
            else {
                continue;
            };
            if item.present && t.missing {
                recovered += 1
            }
            t.missing = !item.present;
            if t.missing {
                missing += 1
            }
            if let Some(path) = item.lyrics {
                if self
                    .s
                    .lyrics_preferences
                    .get(&t.id)
                    .is_none_or(|p| !p.disabled)
                {
                    t.lyrics = Some(path);
                    refresh = true
                }
            }
        }
        if missing > 0 || recovered > 0 {
            self.reindex();
            if !self.loaded && self.current().missing {
                self.s.current = self
                    .s
                    .queue
                    .iter()
                    .find_map(|id| self.playback_key(id))
                    .or(Some("1".into()));
                self.s.position = 0.;
                refresh = true;
            }
            self.notify(if missing > 0 {
                format!("{missing} 首本地文件暂不可用，已在曲库中单列，原歌单保留")
            } else {
                format!("已恢复 {recovered} 首本地歌曲")
            });
        }
        if refresh {
            self.read_lyrics();
            self.discovery.invalidate();
            self.changed()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::{State, Track};
    #[test]
    fn missing_media_is_skipped_and_restored_without_losing_likes() {
        let tmp = std::env::temp_dir().join(format!("shengyu-recheck-{}", rand::random::<u64>()));
        let path = tmp.join("match.wav");
        let state = State {
            tracks: vec![Track {
                id: "test".into(),
                path: Some(path.clone()),
                ..Default::default()
            }],
            liked: vec!["test".into()],
            current: Some("test".into()),
            ..Default::default()
        };
        let mut app = Music::from_state(state, None);
        let check = |app: &mut Music| {
            app.verify_files();
            for _ in 0..500 {
                app.poll_files();
                if app.checks.is_none() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            assert!(app.checks.is_none());
        };
        check(&mut app);
        assert!(app.track("test").unwrap().missing);
        assert_eq!(app.playback_key("test"), None);
        std::fs::create_dir_all(&tmp).unwrap();
        std::fs::write(&path, []).unwrap();
        let lrc = path.with_extension("lrc");
        std::fs::write(&lrc, "[00:00.00]同步测试").unwrap();
        check(&mut app);
        assert_eq!(app.playback_key("test").as_deref(), Some("test"));
        assert_eq!(app.track("test").unwrap().lyrics.as_ref(), Some(&lrc));
        assert_eq!(app.s.liked, ["test"]);
        let _ = std::fs::remove_file(lrc);
        let _ = std::fs::remove_file(path);
        let _ = std::fs::remove_dir(tmp);
    }
}
