import { app } from 'electron'
import { mkdir, readFile, rename, writeFile } from 'fs/promises'
import { dirname, join } from 'path'
import type { AppState, DayLogEntry } from '../shared/ipc'

/**
 * 应用状态持久化：userData/state.json
 *
 * - 原子写（先写 .tmp 再 rename），避免进程被杀时留下半个 JSON；
 * - 500ms 防抖，音量拖动这类高频操作不会打爆磁盘；
 * - 首次无存档时使用默认值；读取或解析失败则禁止写盘，避免空状态覆盖原档。
 */

const STATE_VERSION = 1
let cache: AppState | null = null
let loadFailed = false
let flushTimer: NodeJS.Timeout | undefined
let writing: Promise<void> = Promise.resolve()

export function statePath(): string {
  return join(app.getPath('userData'), 'state.json')
}

export function defaultState(): AppState {
  return {
    version: STATE_VERSION,
    playback: {
      trackId: null,
      position: 0,
      volume: 0.68,
      muted: false,
      shuffled: false,
      repeat: 'off',
      queue: [],
      queueLabel: ''
    },
    imported: [],
    onlineTracks: [],
    liked: [],
    recent: [],
    dayLog: [],
    playlists: [],
    lyricsTexts: {},
    chartSnapshots: {},
    playStats: { hours: new Array(24).fill(0), genres: {}, artists: {} },
    equalizer: { enabled: false, preset: 'flat', gains: [0, 0, 0, 0, 0] },
    settings: {
      // 交叉淡入淡出默认 6 秒（Spotify/Poweramp 同款行为；0 = 关闭）
      crossfadeSec: 6,
      privateSession: false,
      restoreOnLaunch: true,
      trayEnabled: true,
      // 默认亮色：与网易云客户端的浅底观感一致
      theme: 'light',
      fx: 'none',
      lyricsColor: '#ffffff',
      searchHistory: []
    }
  }
}

export async function loadState(): Promise<AppState> {
  if (cache) return cache
  try {
    const raw = await readFile(statePath(), 'utf8')
    // 与启动前的存档校验一致，兼容 Windows 编辑器可能写入的 UTF-8 BOM。
    const parsed = JSON.parse(raw.replace(/^\uFEFF/, '')) as Partial<AppState>
    cache = migrate(parsed)
    loadFailed = false
  } catch (error) {
    if ((error as NodeJS.ErrnoException).code === 'ENOENT') {
      cache = defaultState()
      loadFailed = false
    } else {
      loadFailed = true
      console.error('[state] 读取失败，已禁止写盘以保留原始存档', error)
      throw error
    }
  }
  return cache
}

export function saveState(patch: Partial<AppState>): void {
  if (loadFailed) {
    console.error('[state] 存档尚未成功读取，已忽略保存请求')
    return
  }
  const base = cache ?? defaultState()
  cache = {
    ...base,
    ...patch,
    version: STATE_VERSION,
    playback: { ...base.playback, ...(patch.playback ?? {}) },
    equalizer: { ...base.equalizer, ...(patch.equalizer ?? {}) },
    settings: { ...base.settings, ...(patch.settings ?? {}) }
  }
  scheduleFlush()
}

export async function flushState(): Promise<void> {
  if (flushTimer) {
    clearTimeout(flushTimer)
    flushTimer = undefined
  }
  await write()
  await writing
}

function scheduleFlush(): void {
  if (flushTimer) clearTimeout(flushTimer)
  flushTimer = setTimeout(() => {
    flushTimer = undefined
    void write()
  }, 500)
}

function write(): Promise<void> {
  if (!cache) return Promise.resolve()
  const snapshot = JSON.stringify(cache, null, 2)
  const target = statePath()
  writing = writing
    .then(async () => {
      await mkdir(dirname(target), { recursive: true })
      const tmp = `${target}.tmp`
      await writeFile(tmp, snapshot, 'utf8')
      await rename(tmp, target)
    })
    .catch((error) => {
      console.error('[state] 写入失败', error)
    })
  return writing
}

/**
 * 设置字段的修复与升级。
 * 历史包袱：v1 的 crossfade 是布尔占位（从未被播放逻辑消费），实现交叉淡入淡出后
 * 升级为秒数 —— true 折算 6 秒，false/缺省视为关闭；旧键从落盘结构里剔除。
 */
function migrateSettings(parsed: Partial<AppState['settings']> | undefined): AppState['settings'] {
  const base = defaultState().settings
  const merged = { ...base, ...(parsed ?? {}) } as AppState['settings'] & {
    crossfade?: unknown
    followedHosts?: unknown
  }
  if (typeof merged.crossfadeSec !== 'number' || !Number.isFinite(merged.crossfadeSec)) {
    // 旧档只有布尔占位且默认 true（无 UI 可改），统一折算 6 秒
    merged.crossfadeSec = 6
  }
  merged.crossfadeSec = Math.max(0, Math.min(12, Math.round(merged.crossfadeSec)))
  merged.privateSession = merged.privateSession === true
  delete merged.crossfade
  delete merged.followedHosts
  return merged
}

function migrate(parsed: Partial<AppState>): AppState {
  const base = defaultState()
  // 在线源已从 Audius 迁到网易云：audius- 前缀的旧曲目/收藏/记录引用的是
  // 已经失效的代理地址，全部清掉（网易云曲目走 netease- 前缀，互不影响）
  const isAudius = (id: unknown): boolean => typeof id === 'string' && id.startsWith('audius-')
  const onlineTracks = (Array.isArray(parsed.onlineTracks) ? parsed.onlineTracks : []).filter(
    (meta) => !isAudius(meta?.id)
  )
  const playback = { ...base.playback, ...(parsed.playback ?? {}) }
  const sanitizedPlayback = {
    ...playback,
    trackId: isAudius(playback.trackId) ? null : playback.trackId,
    queue: (playback.queue ?? []).filter((id) => !isAudius(id))
  }
  const playlists = Array.isArray(parsed.playlists)
    ? parsed.playlists.filter(
        (playlist) => playlist?.id !== 'p-online-1' && playlist?.id !== 'p-online-2'
      )
    : []
  return {
    version: STATE_VERSION,
    playback: sanitizedPlayback,
    imported: Array.isArray(parsed.imported) ? parsed.imported : [],
    onlineTracks,
    liked: (Array.isArray(parsed.liked) ? parsed.liked : []).filter((id) => !isAudius(id)),
    recent: (Array.isArray(parsed.recent) ? parsed.recent : []).filter(
      (entry) => !isAudius(entry?.id)
    ),
    // 逐次播放日志：条目形状不对的丢掉，超长的截断（8000 条 ≈ 三年重度使用）
    dayLog: Array.isArray(parsed.dayLog)
      ? parsed.dayLog
          .filter(
            (entry): entry is DayLogEntry =>
              Boolean(entry) &&
              typeof entry.d === 'string' &&
              /^\d{4}-\d{2}-\d{2}$/.test(entry.d) &&
              typeof entry.id === 'string' &&
              !isAudius(entry.id)
          )
          .slice(-8000)
      : [],
    playlists,
    lyricsTexts:
      parsed.lyricsTexts && typeof parsed.lyricsTexts === 'object' ? parsed.lyricsTexts : {},
    chartSnapshots:
      parsed.chartSnapshots && typeof parsed.chartSnapshots === 'object'
        ? parsed.chartSnapshots
        : {},
    playStats: {
      ...base.playStats,
      ...(parsed.playStats ?? {}),
      // 时段桶必须是 24 个，旧档或手改过的档都要补齐
      hours:
        Array.isArray(parsed.playStats?.hours) && parsed.playStats.hours.length === 24
          ? parsed.playStats.hours
          : base.playStats.hours
    },
    equalizer: { ...base.equalizer, ...(parsed.equalizer ?? {}) },
    settings: migrateSettings(parsed.settings)
  }
}
