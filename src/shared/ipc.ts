/**
 * 主进程与渲染进程共用的 IPC 契约。
 * 只放类型与常量，不放实现，避免任何一侧引入另一侧的运行时依赖。
 */

export const IPC = {
  stateLoad: 'state:load',
  stateSave: 'state:save',
  statePath: 'state:path',
  libraryPickFiles: 'library:pick-files',
  libraryPickFolder: 'library:pick-folder',
  libraryResolvePaths: 'library:resolve-paths',
  libraryReadLyrics: 'library:read-lyrics',
  libraryPickLyrics: 'library:pick-lyrics',
  libraryReveal: 'library:reveal',
  libraryCheck: 'library:check',
  chartsFetch: 'charts:fetch',
  radioChannels: 'radio:channels',
  windowMinimize: 'window:minimize',
  windowToggleMaximize: 'window:toggle-maximize',
  windowClose: 'window:close',
  windowIsMaximized: 'window:is-maximized',
  windowMaximizedChanged: 'window:maximized-changed',
  playerReportState: 'player:report-state',
  playerRemoteCommand: 'player:remote-command',
  playerCommand: 'player:command',
  playerSync: 'player:sync',
  playerProgress: 'player:progress',
  windowEnterMini: 'window:enter-mini',
  windowExitMini: 'window:exit-mini',
  windowMiniClosed: 'window:mini-closed',
  windowEnterDesktopLyrics: 'window:enter-desktop-lyrics',
  windowExitDesktopLyrics: 'window:exit-desktop-lyrics',
  lyricsLine: 'lyrics:line',
  lyricsColor: 'lyrics:color',
  lyricsGetColor: 'lyrics:get-color',
  lyricsSearchOnline: 'lyrics:search-online',
  lyricsMatchOnline: 'lyrics:match-online',
  windowThemeBackground: 'window:theme-background',
  posterSave: 'poster:save',
  posterReadImage: 'poster:read-image',
  appVersions: 'app:versions'
} as const

/** 主进程向所有窗口（主窗 + 迷你窗）广播的播放状态。 */
export interface PlayerSyncPayload {
  title: string
  artist: string
  album: string
  /** 生成封面变体名或协议 URL */
  cover: string | null
  origin: string
  isPlaying: boolean
  position: number
  duration: number
}

/** 托盘、媒体键、缩略图工具栏统一下发的远程指令。 */
export type RemoteCommand =
  | 'play-pause'
  | 'play'
  | 'pause'
  | 'next'
  | 'previous'
  | 'stop'
  | 'like'
  | 'volume-up'
  | 'volume-down'

/** 主进程扫描出的一条本地音轨元数据。 */
export interface LocalTrackMeta {
  /** 由绝对路径派生的稳定 ID：local-<hash> */
  id: string
  path: string
  /** 可直接喂给 <audio> / <img> 的自定义协议地址 */
  url: string
  title: string
  artist: string
  album: string
  /** 标签或容器头能算出的时长（秒）；0 表示需要渲染层探测 */
  duration: number
  format: string
  size: number
  modifiedAt: number
  /** 内嵌封面缓存后的协议地址 */
  coverUrl?: string
  /** 同目录同名 .lrc 侧车文件 */
  lyricsPath?: string
  trackNo?: number
  year?: string
  sampleRate?: number
  bitrate?: number
}

/**
 * 在线榜单：网易云官方榜单（music.163.com 公开接口，国内直连无需代理）。
 * key 即网易云榜单歌单 id，主进程按这份白名单校验，避免渲染层塞任意值进来。
 * 每次加载会做一次**可播性过滤**：免费曲目才进榜（VIP 曲目拿不到外链，过滤掉而不是给个放不出来的歌）。
 */
export const NETEASE_CHARTS = [
  { key: '19723756', label: '飙升榜' },
  { key: '3779629', label: '新歌榜' },
  { key: '3778678', label: '热歌榜' },
  { key: '2884035', label: '原创榜' },
  { key: '991319590', label: '中文说唱榜' },
  { key: '1978921795', label: '电音榜' },
  { key: '5059642708', label: '国风榜' },
  { key: '71385702', label: 'ACG榜' },
  { key: '5059633707', label: '摇滚榜' },
  { key: '71384707', label: '古典榜' }
] as const

/** 一条在线曲目（网易云）。音频由主进程解析外链并代理，渲染层不接触第三方域名。 */
export interface OnlineTrackMeta {
  /** netease-<songId> */
  id: string
  title: string
  artist: string
  album: string
  /** 完整曲目时长（秒） */
  duration: number
  /** shengyu-media:// 代理地址（主进程解析外链后转发），可拖动进度 */
  url: string
  /** 专辑封面直链（p1/p2.music.126.net，CSP img-src 已放行，仅展示用） */
  coverUrl: string
  /** 网易云榜单接口没有流派字段，恒为空串（保留以兼容曲库序列化与搜索匹配） */
  genre: string
  /** 榜单名次，从 1 开始 */
  rank: number
  /** 网易云「热度」pop（0-100），不是播放量 */
  playCount: number
  /** 该接口不提供，恒为 0（UI 已按 0 隐藏） */
  favoriteCount: number
  /** 同上，恒为 0 */
  repostCount: number
}

export interface ChartResult {
  /** 缓存键：榜单歌单 id */
  key: string
  /** 榜单名（如「热歌榜」） */
  genreLabel: string
  /** 官方的更新频率描述（如「每周五更新」「刚刚更新」） */
  periodLabel: string
  updatedAt: number
  /** 因 VIP/无版权被可播性过滤掉的曲目数 */
  skipped: number
  tracks: OnlineTrackMeta[]
}

/**
 * 一个电台频道：央广 CNR 国家广播的公开 HLS 直连流（国内直连，无需代理）。
 * 公开接口不提供在线人数与主播信息，相关字段恒为空 —— UI 据此隐藏，不编造数字。
 */
export interface RadioChannel {
  /** cnr-<频道码> */
  id: string
  title: string
  description: string
  /** 归组后的中文分类（音乐 / 乡土 / 生活） */
  genre: string
  /** 频道的中文标签串 */
  genres: string[]
  /** 国家广播无「主播」维度，恒为空串；热门主播区块据此整体隐藏 */
  dj: string
  /** 上游不提供在线人数，恒为 0 */
  listeners: number
  coverUrl: string
  /** 经主进程代理的 HLS 播放列表地址（m3u8 重写 + 段转发） */
  url: string
  lastPlaying: string
}

export interface RadioGenreGroup {
  name: string
  channels: RadioChannel[]
}

export interface RadioChannelsResult {
  updatedAt: number
  /** 全部频道当前在线人数合计 */
  totalListeners: number
  groups: RadioGenreGroup[]
  channels: RadioChannel[]
}

/** 榜单名次快照，用于算出真实的升降趋势。 */
export interface ChartSnapshot {
  /** YYYY-MM-DD；同一天内不重复记录 */
  date: string
  /** trackId → 名次 */
  ranks: Record<string, number>
}

/**
 * 听歌画像的原始计数。
 * 有了它，「你常在深夜听歌」「偏好氛围与电子」才是真实推导而非编造。
 */
export interface PlayStats {
  /** 24 个时段桶，下标为小时 */
  hours: number[]
  /** 流派 → 播放次数 */
  genres: Record<string, number>
  /** 音乐人 → 播放次数 */
  artists: Record<string, number>
}

export interface ImportResult {
  tracks: LocalTrackMeta[]
  /** 用户取消对话框 */
  canceled: boolean
  /** 扫描到但无法解析的文件数 */
  skipped: number
  /** 本次导入涉及的根目录，主进程用它维护读取白名单 */
  roots: string[]
}

export interface AppVersions {
  app: string
  electron: string
  chrome: string
  node: string
  v8: string
  platform: string
}

export type RepeatMode = 'off' | 'all' | 'one'

export interface PersistedPlayback {
  trackId: string | null
  position: number
  volume: number
  muted: boolean
  shuffled: boolean
  repeat: RepeatMode
  queue: string[]
  queueLabel: string
}

export interface PersistedPlaylist {
  id: string
  title: string
  description: string
  trackIds: string[]
  cover: string
  eyebrow: string
  /** 用户自建歌单可改名/删除 */
  custom: boolean
  createdAt: number
}

export interface PersistedRecentPlay {
  id: string
  at: number
  count: number
}

/**
 * 一条每日播放日志：d 为**本地**日期 YYYY-MM-DD。
 * 与 recent 的 count 不同，这是逐次播放的事件流 —— 时光机的热力图与「回到某天」都靠它。
 */
export interface DayLogEntry {
  d: string
  id: string
}

/** 歌词海报保存结果。取消时 ok 为 false 且无 message（不算错误）。 */
export interface PosterSaveResult {
  ok: boolean
  path?: string
  canceled?: boolean
  message?: string
}

export interface PersistedEqualizer {
  enabled: boolean
  preset: string
  /** 5 段增益，dB，顺序与 EQ_BANDS 对应 */
  gains: number[]
}

export interface AppState {
  version: number
  playback: PersistedPlayback
  imported: LocalTrackMeta[]
  /**
   * 用户从在线榜单导入曲库的曲目。
   * 必须与 imported 分开存：imported 的 path 会被启动流程当作真实磁盘路径
   * 建协议白名单、并参与本地文件校验，混入在线曲会误删。
   */
  onlineTracks: OnlineTrackMeta[]
  liked: string[]
  recent: PersistedRecentPlay[]
  /** 逐次播放的事件流（本地日期），时光机页用 */
  dayLog: DayLogEntry[]
  playlists: PersistedPlaylist[]
  equalizer: PersistedEqualizer
  /** 用户为任意曲目（演示/在线等）手动导入的歌词文本，key 为曲目 ID */
  lyricsTexts: Record<string, string>
  /** 各榜单上一次加载时的名次，按榜单缓存键索引 */
  chartSnapshots: Record<string, ChartSnapshot>
  /** 听歌画像的原始计数 */
  playStats: PlayStats
  settings: {
    /**
     * 交叉淡入淡出（crossfade）时长，秒；0 = 关闭。
     * 旧档里该字段曾是布尔占位（从未实现），由 state-store 的 migrate 折算成秒数。
     */
    crossfadeSec: number
    /** 私密收听：开启期间不记录最近播放、每日日志与听歌画像 */
    privateSession: boolean
    restoreOnLaunch: boolean
    trayEnabled: boolean
    theme: string
    fx: string
    lyricsColor: string
    searchHistory: string[]
  }
}

export interface LyricsPickResult {
  canceled: boolean
  path: string | null
  text: string | null
}

/**
 * 一条在线歌词匹配结果（网易云歌词公开接口，国内直连）。
 * shape 与来源解耦：字段名沿用通用语义，渲染层不感知上游是谁。
 * 歌词文本只在主进程与结果对象里流转，渲染层拿到的没有第三方域名。
 */
export interface OnlineLyricsMatch {
  trackName: string
  artistName: string
  albumName: string
  /** 曲目时长（秒），用于与本地曲目做匹配度判断 */
  duration: number
  /** 上游标记为纯音乐（无人声） */
  instrumental: boolean
  /** 带时间戳的同步歌词（LRC 格式），可能为空 */
  syncedLyrics: string | null
  /** 无时间戳的纯文本歌词，可能为空 */
  plainLyrics: string | null
}

export const AUDIO_EXTENSIONS = [
  '.mp3',
  '.flac',
  '.wav',
  '.m4a',
  '.aac',
  '.ogg',
  '.oga',
  '.opus',
  '.wma',
  '.mp4',
  '.webm'
] as const

export const MEDIA_SCHEME = 'shengyu-media'
