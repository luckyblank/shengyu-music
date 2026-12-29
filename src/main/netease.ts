import type { OnlineLyricsMatch, OnlineTrackMeta } from '../shared/ipc'
import { NETEASE_CHARTS, MEDIA_SCHEME } from '../shared/ipc'

/**
 * 在线音乐：网易云公开接口（music.163.com，国内直连无需任何代理）。
 *
 * 只用**匿名可访问**的公开端点，不引入登录、签名或第三方镜像：
 *  - 榜单   `/api/playlist/detail?id=<榜单歌单id>`
 *  - 播放址 `/api/song/enhance/player/url?ids=[..]&br=320000`（免费曲返回 CDN 直链，VIP 曲 url 为 null）
 *  - 歌词   `/api/song/lyric?id=..&lv=1&tv=-1`（LRC 同步歌词）
 *  - 搜索   `/api/search/get/web?s=..&type=1`（本地文件的歌词匹配走它）
 *
 * 两条纪律：
 *  - 音频与封面一律经 shengyu-media:// 代理，渲染层只见本地协议（CSP 不放行第三方域名）；
 *  - **可播性过滤**：榜单加载时就解析一次播放地址，VIP/无版权（url=null）的曲目直接剔除，
 *    宁可榜单短一点，也不给一首点开放不出来的歌。
 */

const API = 'https://music.163.com'
const REQUEST_TIMEOUT = 12_000
const CACHE_TTL = 10 * 60 * 1000
/** 外链 CDN 地址带签名（实测半小时量级过期），缓存时长必须明显短于它 */
const STREAM_URL_TTL = 8 * 60 * 1000
/** 单个榜单最多收多少首（可播性过滤之后） */
const CHART_LIMIT = 40

/** 曲目 id 必须是网易云的数字 songId，代理层据此拒绝任意字符串。 */
export const NETEASE_ID_PATTERN = /^\d{1,20}$/

/** 生成走本地协议的音频代理地址；渲染层拿到的是这个，而不是网易云的原始地址。 */
export function toRemoteMediaUrl(songId: string): string {
  return `${MEDIA_SCHEME}://remote/?src=netease&id=${encodeURIComponent(songId)}`
}

async function requestJson<T>(url: string): Promise<T> {
  const response = await fetch(url, { signal: AbortSignal.timeout(REQUEST_TIMEOUT) })
  if (!response.ok) throw new Error(`网易云接口返回 ${response.status}`)
  return (await response.json()) as T
}

/** 网络层失败（断网/DNS）统一翻成可读文案 —— invoke 的原始 TypeError 用户看不懂。 */
function friendly(error: unknown): never {
  if (
    error instanceof Error &&
    /fetch failed|network|ECONN|ENOTFOUND|timeout/i.test(error.message)
  ) {
    throw new Error('网络连接失败，请检查网络后重试')
  }
  throw error as Error
}

interface NeteaseTrack {
  id?: number
  name?: string
  duration?: number
  pop?: number
  artists?: { name?: string }[]
  album?: { name?: string; picUrl?: string }
}

interface NeteasePlaylistResult {
  result?: {
    tracks?: NeteaseTrack[]
    updateFrequency?: string
    name?: string
  }
}

/** 批量解析播放地址：返回 id → url（免费曲才有 url）。 */
async function resolveStreamUrls(ids: number[]): Promise<Map<number, string>> {
  if (!ids.length) return new Map()
  const query = ids.join(',')
  const payload = await requestJson<{ data?: { id?: number; url?: string | null }[] }>(
    `${API}/api/song/enhance/player/url?ids=[${query}]&br=320000`
  )
  const map = new Map<number, string>()
  for (const item of payload.data ?? []) {
    if (item.id && item.url) map.set(item.id, item.url)
  }
  return map
}

interface ChartCacheEntry {
  at: number
  result: {
    key: string
    genreLabel: string
    periodLabel: string
    tracks: OnlineTrackMeta[]
    skipped: number
  }
}

const chartCache = new Map<string, ChartCacheEntry>()

/** 拉一个网易云榜单：取曲目 → 批量可播性过滤 → 组装 OnlineTrackMeta。 */
export async function fetchChart(chartKey: string): Promise<{
  key: string
  genreLabel: string
  periodLabel: string
  updatedAt: number
  skipped: number
  tracks: OnlineTrackMeta[]
}> {
  const chart = NETEASE_CHARTS.find((item) => item.key === chartKey)
  if (!chart) throw new Error(`不支持的榜单：${chartKey}`)

  const cached = chartCache.get(chartKey)
  if (cached && Date.now() - cached.at < CACHE_TTL)
    return { ...cached.result, updatedAt: cached.at }

  try {
    const payload = await requestJson<NeteasePlaylistResult>(
      `${API}/api/playlist/detail?id=${chartKey}`
    )
    const raw = payload.result?.tracks ?? []
    const updateFrequency = payload.result?.updateFrequency ?? ''

    // 一次批量请求解出全部播放地址：url 为 null 即 VIP/无版权，进不了榜
    const ids = raw.map((track) => track.id).filter((id): id is number => typeof id === 'number')
    const playable = await resolveStreamUrls(ids)

    // 只计确实没有音频外链的曲目；40 首上限后的条目不算 VIP/无版权过滤。
    const skipped = raw.filter(
      (item) => typeof item.id !== 'number' || !playable.has(item.id)
    ).length
    const tracks: OnlineTrackMeta[] = []
    const seen = new Set<number>()
    for (const item of raw) {
      if (typeof item.id !== 'number' || !playable.has(item.id)) continue
      if (seen.has(item.id)) continue
      seen.add(item.id)
      const songId = String(item.id)
      tracks.push({
        id: `netease-${songId}`,
        title: item.name?.trim() || '未命名曲目',
        artist:
          item.artists
            ?.map((a) => a.name?.trim())
            .filter(Boolean)
            .join('/') || '未知艺人',
        album: item.album?.name?.trim() ?? '',
        duration: Math.round((item.duration ?? 0) / 1000),
        url: toRemoteMediaUrl(songId),
        // 封面用官方直链（https 化），仅 <img> 展示，CSP img-src 已放行
        coverUrl: (item.album?.picUrl ?? '').replace(/^http:\/\//, 'https://'),
        genre: '',
        rank: tracks.length + 1,
        playCount: item.pop ?? 0,
        favoriteCount: 0,
        repostCount: 0
      })
      if (tracks.length >= CHART_LIMIT) break
    }

    if (!tracks.length) {
      throw new Error('这个榜单暂时没有可播放的曲目')
    }

    const result = {
      key: chartKey,
      genreLabel: chart.label,
      // 官方的更新频率描述（如「每周五更新」），界面如实展示
      periodLabel: updateFrequency,
      tracks,
      skipped
    }
    chartCache.set(chartKey, { at: Date.now(), result })
    return { ...result, updatedAt: Date.now() }
  } catch (error) {
    friendly(error)
  }
}

interface StreamCacheEntry {
  at: number
  url: string
}

const streamCache = new Map<string, StreamCacheEntry>()

/**
 * 解析单首曲目的播放地址（代理转发时调用）。
 * 返回 null = 该曲目当前不可播（VIP / 下架），代理层据此返回 502。
 */
export async function resolveNeteaseStream(songId: string): Promise<string | null> {
  if (!NETEASE_ID_PATTERN.test(songId)) return null
  const cached = streamCache.get(songId)
  if (cached && Date.now() - cached.at < STREAM_URL_TTL) return cached.url
  try {
    const map = await resolveStreamUrls([Number(songId)])
    const url = map.get(Number(songId)) ?? null
    if (url) streamCache.set(songId, { at: Date.now(), url })
    else streamCache.delete(songId)
    return url
  } catch {
    return null
  }
}

interface NeteaseSongDetail {
  songs?: { id?: number; album?: { picUrl?: string } }[]
}

/** 解析单曲封面直链（歌词海报把封面画进 canvas 时经代理转发，避免画布污染）。 */
export async function resolveNeteaseCover(songId: string): Promise<string | null> {
  if (!NETEASE_ID_PATTERN.test(songId)) return null
  try {
    const payload = await requestJson<NeteaseSongDetail>(`${API}/api/song/detail?ids=[${songId}]`)
    const pic = payload.songs?.[0]?.album?.picUrl ?? null
    return pic ? pic.replace(/^http:\/\//, 'https://') : null
  } catch {
    return null
  }
}

/* ------------------------------- 在线歌词 ------------------------------- */

interface NeteaseLyricPayload {
  lrc?: { lyric?: string }
  tlyric?: { lyric?: string }
}

async function fetchLyricById(songId: string): Promise<string | null> {
  const payload = await requestJson<NeteaseLyricPayload>(
    `${API}/api/song/lyric?id=${songId}&lv=1&kv=1&tv=-1`
  )
  const synced = payload.lrc?.lyric?.trim() ?? ''
  return synced || null
}

/**
 * 为曲目自动匹配歌词：
 *  - 网易云曲目（trackId 前缀 netease-）直接按歌曲 id 拿歌词，零搜索、零歧义；
 *  - 本地/演示曲目先按「曲名 + 歌手」搜索，再挑时长最接近（±6s）的候选逐个取歌词。
 * 返回 null 表示没找到 —— 调用方静默跳过即可。
 */
export async function matchOnlineLyrics(
  title: string,
  artist: string,
  album: string,
  duration: number,
  trackId = ''
): Promise<OnlineLyricsMatch | null> {
  const cleanTitle = clampText(title)
  if (!cleanTitle) return null
  const cleanArtist = clampText(artist)
  const cleanDuration =
    typeof duration === 'number' && Number.isFinite(duration) ? Math.max(0, duration) : 0

  // 网易云曲目：id 直查，不需要任何匹配
  if (trackId.startsWith('netease-')) {
    const songId = trackId.slice('netease-'.length)
    if (NETEASE_ID_PATTERN.test(songId)) {
      try {
        const synced = await fetchLyricById(songId)
        if (synced) return toMatch(cleanTitle, cleanArtist, album, cleanDuration, synced)
      } catch {
        return null
      }
    }
  }

  const candidates = await searchNeteaseSongs(`${cleanTitle} ${cleanArtist}`.trim())
  let best: OnlineLyricsMatch | null = null
  let bestGap = Number.POSITIVE_INFINITY
  for (const item of candidates) {
    const gap =
      cleanDuration > 0 && item.duration > 0 ? Math.abs(item.duration - cleanDuration) : Infinity
    // 时长偏差超过容差的多半是同名不同版本（重混/现场），宁缺毋滥
    if (Number.isFinite(gap) && gap > 6) continue
    if (gap < bestGap) {
      try {
        const synced = await fetchLyricById(item.songId)
        if (!synced) continue
        best = toMatch(item.trackName, item.artistName, item.albumName, item.duration, synced)
        bestGap = gap
        if (gap <= 1) break
      } catch {
        continue
      }
    }
  }
  return best
}

function toMatch(
  trackName: string,
  artistName: string,
  albumName: string,
  duration: number,
  syncedLyrics: string
): OnlineLyricsMatch {
  return {
    trackName,
    artistName,
    albumName,
    duration,
    instrumental: false,
    plainLyrics: null,
    syncedLyrics
  }
}

/** 手动搜索（歌词面板的搜索框）：按关键词搜歌，取前几首并直接附带歌词。 */
export async function searchOnlineLyrics(query: string): Promise<OnlineLyricsMatch[]> {
  const cleanQuery = clampText(query)
  if (!cleanQuery) return []
  try {
    const candidates = await searchNeteaseSongs(cleanQuery, 12)
    const out: OnlineLyricsMatch[] = []
    for (const item of candidates) {
      try {
        const synced = await fetchLyricById(item.songId)
        if (!synced) continue
        out.push(toMatch(item.trackName, item.artistName, item.albumName, item.duration, synced))
        if (out.length >= 8) break
      } catch {
        /* 单条歌词取失败只跳过它 */
      }
    }
    return out
  } catch (error) {
    friendly(error)
  }
}

function clampText(value: unknown, max = 200): string {
  return typeof value === 'string' ? value.trim().slice(0, max) : ''
}

interface NeteaseSearchPayload {
  result?: {
    songs?: {
      id?: number
      name?: string
      duration?: number
      artists?: { name?: string }[]
      album?: { name?: string; picUrl?: string }
    }[]
  }
}

interface SearchSong {
  songId: string
  trackName: string
  artistName: string
  albumName: string
  duration: number
}

async function searchNeteaseSongs(query: string, limit = 20): Promise<SearchSong[]> {
  const payload = await requestJson<NeteaseSearchPayload>(
    `${API}/api/search/get/web?s=${encodeURIComponent(query)}&type=1&limit=${limit}`
  )
  const songs = payload.result?.songs ?? []
  const out: SearchSong[] = []
  for (const song of songs) {
    if (typeof song.id !== 'number') continue
    out.push({
      songId: String(song.id),
      trackName: song.name?.trim() || '未命名曲目',
      artistName:
        song.artists
          ?.map((a) => a.name?.trim())
          .filter(Boolean)
          .join('/') || '未知艺人',
      albumName: song.album?.name?.trim() ?? '',
      duration: Math.round((song.duration ?? 0) / 1000)
    })
  }
  return out
}
