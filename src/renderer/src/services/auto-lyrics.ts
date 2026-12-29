import { watch } from 'vue'
import { demoLyrics } from '../data/catalog'
import * as player from '../stores/player'
import { attachLyricsText, customLyrics } from '../stores/library'

/**
 * 在线歌词自动匹配（对标网易云/QQ 音乐的「歌词自动匹配」）。
 *
 * 跟随当前播放曲目：手动挂载/内置/侧车歌词都没有时，才向网易云公开接口发起一次
 * 匹配；命中即写入 customLyrics（面板与桌面歌词的原有链路自动生效），并缓存
 * 落盘 —— 同一首歌整个生命周期只请求一次。
 *
 * 失败一律静默：歌词服务只是增益，不允许打扰听歌。
 */

/** 本会话已尝试过的曲目（含未命中的），避免切歌往返反复打接口 */
const attempted = new Set<string>()

/** 该曲目是否已有可用歌词来源（自定义/内置/侧车任一）。 */
function hasLyricsSource(trackId: string, lyricsPath?: string): boolean {
  if (customLyrics.value[trackId]) return true
  if (demoLyrics[trackId]) return true
  return Boolean(lyricsPath)
}

/** 启动跟随（App 挂载时调用一次）。 */
export function startAutoLyrics(): void {
  let runSeq = 0
  watch(
    () => player.currentTrack.value?.id,
    async (id) => {
      const seq = ++runSeq
      const track = player.currentTrack.value
      if (!id || !track) return
      // 电台是直播流没有固定曲目；演示曲自带歌词；已有歌词来源的不覆盖用户数据
      if (track.origin === 'radio' || track.origin === 'demo') return
      if (hasLyricsSource(id, track.lyricsPath)) return
      if (attempted.has(id)) return
      attempted.add(id)
      if (!track.title.trim()) return
      try {
        // 传入曲目 id：网易云曲目可直接按歌曲 id 取歌词，跳过搜索匹配
        const match = await window.shengyu.matchOnlineLyrics(
          track.title,
          track.artist,
          track.album,
          track.duration,
          track.id
        )
        const text = match?.syncedLyrics || match?.plainLyrics
        if (!text) return
        attachLyricsText(id, text)
        // 匹配完成时用户已切走就静默入缓存，不弹提示
        if (seq === runSeq && player.currentId.value === id) {
          window.ui?.toast?.(`已在线匹配《${track.title}》的歌词`, 'success')
        }
      } catch {
        /* 服务不可用：当作没找到，不打扰 */
      }
    },
    { immediate: true }
  )
}
