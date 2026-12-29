/**
 * 展示层格式化。
 *
 * 此前 TrackList.vue / PlayerBar.vue / App.vue 各有一份私有的 formatTime，
 * 行为略有差异（有的把非法值显示为 0:00，有的显示 --:--）。这里统一。
 */

/** 秒 → `m:ss`；非法值（电台流、未探测到时长）显示 `--:--`。 */
export const formatTime = (seconds: number): string => {
  if (!Number.isFinite(seconds) || seconds <= 0) return '--:--'
  const total = Math.floor(seconds)
  const hours = Math.floor(total / 3600)
  const minutes = Math.floor((total % 3600) / 60)
  const rest = total % 60
  return hours > 0
    ? `${hours}:${String(minutes).padStart(2, '0')}:${String(rest).padStart(2, '0')}`
    : `${minutes}:${String(rest).padStart(2, '0')}`
}

/** 播放量：按国内音乐客户端的读法走万/亿进制。0 或缺失返回空串，由调用方决定要不要占位。 */
export const formatPlays = (count: number): string => {
  if (!count) return ''
  if (count >= 100_000_000) return `${(count / 100_000_000).toFixed(1)}亿`
  if (count >= 10_000) return `${(count / 10_000).toFixed(1)}万`
  return String(count)
}

/** 收听人数：电台用，人数少时直接给原值，不做「万」的压缩。 */
export const formatListeners = (count: number): string =>
  count > 0 ? `${formatPlays(count) || count} 人正在收听` : '暂无在线数据'

/**
 * 计数：只要数字本身（万/亿进制压缩），0 或缺失给一个占位符。
 * 卡片角标要的是「7984」而不是「7984 人正在收听」这种整句。
 */
export const formatCount = (count: number): string => (count > 0 ? formatPlays(count) : '—')

/** 相对时间：刚刚 / N 分钟前 / N 小时前 / N 天前 / 具体日期。 */
export const relativeTime = (at: number): string => {
  if (!at) return '—'
  const minutes = Math.floor((Date.now() - at) / 60000)
  if (minutes < 1) return '刚刚'
  if (minutes < 60) return `${minutes} 分钟前`
  const hours = Math.floor(minutes / 60)
  if (hours < 24) return `${hours} 小时前`
  const days = Math.floor(hours / 24)
  if (days < 30) return `${days} 天前`
  return new Date(at).toLocaleDateString('zh-CN')
}

/** 「9月19日 星期五」。用函数而非常量，避免跨天时不刷新。 */
export const todayLabel = (): string =>
  new Date().toLocaleDateString('zh-CN', { month: 'long', day: 'numeric', weekday: 'long' })

/** 按时段给出问候语。 */
export const greeting = (): string => {
  const hour = new Date().getHours()
  if (hour < 6) return '夜深了'
  if (hour < 12) return '早上好'
  if (hour < 18) return '下午好'
  return '晚上好'
}

/** 本地日期 YYYY-MM-DD，用于榜单快照比对。 */
export const todayKey = (): string => new Date().toISOString().slice(0, 10)

/**
 * 本地时区的 YYYY-MM-DD。
 * todayKey 走 UTC（榜单快照沿用），播放日志必须按用户所在的「今天」记账，
 * 否则每天 0-8 点听的歌都会被记到昨天头上。
 */
export const localDayKey = (date = new Date()): string => {
  const year = date.getFullYear()
  const month = String(date.getMonth() + 1).padStart(2, '0')
  const day = String(date.getDate()).padStart(2, '0')
  return `${year}-${month}-${day}`
}

/** 本地日期的展示名：今天 / 昨天 / 8月30日 周六。 */
export const friendlyDay = (key: string): string => {
  const today = localDayKey()
  const yesterday = localDayKey(new Date(Date.now() - 86_400_000))
  if (key === today) return '今天'
  if (key === yesterday) return '昨天'
  const [year, month, day] = key.split('-').map(Number)
  if (!year || !month || !day) return key
  const weekday = new Date(year, month - 1, day).toLocaleDateString('zh-CN', { weekday: 'long' })
  const label = new Date(year, month - 1, day).toLocaleDateString('zh-CN', {
    month: 'long',
    day: 'numeric'
  })
  // 跨年的日子把年份带上，时光机才有「回到过去」的实感
  return year === new Date().getFullYear() ? `${label} ${weekday}` : `${year}年${label} ${weekday}`
}
