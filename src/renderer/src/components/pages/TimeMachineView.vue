<script setup lang="ts">
import { computed, ref } from 'vue'
import AppIcon from '../AppIcon.vue'
import SectionHeading from '../music/SectionHeading.vue'
import SongList from '../music/SongList.vue'
import { playAll } from '../../composables/usePlaybackActions'
import { loggedDays, playsByDay, tracksOfDay } from '../../stores/library'
import * as ui from '../../stores/ui'
import { friendlyDay, localDayKey } from '../../utils/format'
import type { Track } from '../../types/music'

/**
 * 时光机 —— 每日播放日志的可视化与「空降」重播。
 *
 * 数据全部来自 dayLog 的真实记录：热力图是日期 → 播放次数，
 * 「回到这一天」的队列就是当天实际听过的歌（按首播顺序去重）。
 * 没有记录就直说，不编造历史。
 */

const DAY_MS = 86_400_000
/** 热力图周数：半年节奏，再长压缩后格子会小到点不准 */
const WEEKS = 26
const WEEKDAY_LABELS = ['一', '', '三', '', '五', '', '日']

interface Cell {
  /** 本地日期 YYYY-MM-DD；未来日期为 null */
  key: string | null
  count: number
  /** 是否在展示的未来侧（本月之后的格子直接留空） */
  future: boolean
}

interface WeekColumn {
  label: string
  cells: Cell[]
}

/** 从本周起往前数 WEEKS 周；列内按周一 → 周日排列 */
const grid = computed<WeekColumn[]>(() => {
  const today = new Date()
  today.setHours(0, 0, 0, 0)
  // 本周的周一（getDay: 周日=0）
  const monday = new Date(today)
  monday.setDate(today.getDate() - ((today.getDay() + 6) % 7))
  const counts = playsByDay.value
  const columns: WeekColumn[] = []
  let lastMonth = -1
  for (let week = WEEKS - 1; week >= 0; week -= 1) {
    const start = new Date(monday.getTime() - week * 7 * DAY_MS)
    const cells: Cell[] = []
    for (let day = 0; day < 7; day += 1) {
      const date = new Date(start.getTime() + day * DAY_MS)
      const key = localDayKey(date)
      cells.push({
        key: key,
        count: counts[key] ?? 0,
        future: date.getTime() > today.getTime()
      })
    }
    const month = start.getMonth()
    columns.push({ label: month !== lastMonth ? `${month + 1}月` : '', cells })
    lastMonth = month
  }
  return columns
})

const today = localDayKey()

const levelOf = (count: number): number => {
  if (count <= 0) return 0
  if (count <= 2) return 1
  if (count <= 5) return 2
  if (count <= 9) return 3
  return 4
}

const cellTitle = (cell: Cell): string =>
  cell.key ? `${cell.key} · ${cell.count ? `${cell.count} 次播放` : '无记录'}` : ''

const selectDay = (cell: Cell): void => {
  if (!cell.key || cell.future) return
  selectedDay.value = cell.key
}

/* ------------------------------ 概览统计 ------------------------------ */

const totalDays = computed(() => loggedDays.value.length)
const totalEvents = computed(() =>
  Object.values(playsByDay.value).reduce((sum, count) => sum + count, 0)
)

/** 连续听歌天数：从今天（或昨天）往前数连续有记录的日子 */
const streak = computed(() => {
  const counts = playsByDay.value
  if (!Object.keys(counts).length) return 0
  const cursor = new Date()
  cursor.setHours(0, 0, 0, 0)
  if (!counts[localDayKey(cursor)]) {
    cursor.setTime(cursor.getTime() - DAY_MS)
    // 昨天也断档就谈不上「连续」
    if (!counts[localDayKey(cursor)]) return 0
  }
  let days = 0
  while (counts[localDayKey(cursor)]) {
    days += 1
    cursor.setTime(cursor.getTime() - DAY_MS)
  }
  return days
})

const wildestDay = computed(() => {
  let best: { key: string; count: number } | null = null
  for (const [key, count] of Object.entries(playsByDay.value)) {
    if (!best || count > best.count) best = { key, count }
  }
  return best
})

/* ------------------------------ 选中的一天 ------------------------------ */

const selectedDay = ref<string | null>(null)
const dayTracks = computed<Track[]>(() => (selectedDay.value ? tracksOfDay(selectedDay.value) : []))
const dayEvents = computed(() => (selectedDay.value ? playsByDay.value[selectedDay.value] ?? 0 : 0))

const rewindToDay = (day: string): void => {
  const tracks = tracksOfDay(day)
  if (!tracks.length) {
    ui.toast('那天的歌已不在曲库里，只留在了记忆里', 'info')
    return
  }
  playAll(tracks, 'library')
  ui.toast(`回到 ${friendlyDay(day)}，正在重播那天的 ${tracks.length} 首`, 'success')
}

/* ------------------------------ 随机空降 ------------------------------ */

const traveling = ref(false)
const travelTarget = ref<string | null>(null)

/** 按播放次数加权的随机日子：听得越多的一天越容易被「抽中」 */
const rollTravelDay = (): string => {
  const days = loggedDays.value
  const total = days.reduce((sum, day) => sum + playsByDay.value[day], 0)
  let ticket = Math.random() * total
  for (const day of days) {
    ticket -= playsByDay.value[day]
    if (ticket <= 0) return day
  }
  return days[days.length - 1]
}

const randomTravel = (): void => {
  if (!loggedDays.value.length || traveling.value) return
  const day = rollTravelDay()
  const tracks = tracksOfDay(day)
  if (!tracks.length) {
    ui.toast('那天的歌已不在曲库里，换一次手气吧', 'info')
    return
  }
  travelTarget.value = day
  traveling.value = true
  window.setTimeout(() => {
    traveling.value = false
    selectedDay.value = day
    playAll(tracks, 'library')
    ui.toast(`空降成功：${friendlyDay(day)} · ${tracks.length} 首`, 'success')
  }, 1600)
}
</script>

<template>
  <section class="page-view">
    <header class="page-head">
      <div>
        <h1>时光机</h1>
        <p>每一格都是真实听过的一天。点一格，回到那一天。</p>
      </div>
      <button class="travel-button" :disabled="!totalDays || traveling" @click="randomTravel">
        <AppIcon name="dice" :size="17" />
        随机空降
      </button>
    </header>

    <!-- 空态：还没有任何播放记录 -->
    <div v-if="!totalDays" class="empty">
      <span class="empty-icon"><AppIcon name="rewind" :size="26" /></span>
      <p>还没有时光痕迹</p>
      <small>去听几首歌吧 —— 从明天起，这里的每一格都会替你记住那一天。</small>
    </div>

    <template v-else>
      <!-- 概览 -->
      <div class="stats">
        <div class="stat">
          <strong>{{ totalDays }}</strong>
          <span>有记录的日子</span>
        </div>
        <div class="stat">
          <strong>{{ totalEvents }}</strong>
          <span>累计播放次数</span>
        </div>
        <div class="stat">
          <strong>{{ streak }}</strong>
          <span>连续听歌天数</span>
        </div>
        <div class="stat" :title="wildestDay ? `${wildestDay.key} · ${wildestDay.count} 次` : ''">
          <strong>{{ wildestDay ? wildestDay.count : '—' }}</strong>
          <span> 最沉迷的一天{{ wildestDay ? `（${friendlyDay(wildestDay.key)}）` : '' }} </span>
        </div>
      </div>

      <!-- 热力图日历 -->
      <section class="block">
        <SectionHeading title="播放日历" note="近半年 · 颜色越深那天听得越多" />
        <div class="heatmap-wrap">
          <div class="heatmap">
            <div class="weekday-rail">
              <small v-for="(label, index) in WEEKDAY_LABELS" :key="index">{{ label }}</small>
            </div>
            <div class="heatmap-grid">
              <div v-for="(column, weekIndex) in grid" :key="weekIndex" class="heatmap-col">
                <small class="month-label">{{ column.label }}</small>
                <button
                  v-for="cell in column.cells"
                  :key="`${column.label}-${cell.key}`"
                  class="cell"
                  :class="[
                    `level-${cell.future ? 'future' : levelOf(cell.count)}`,
                    {
                      today: cell.key === today,
                      selected: cell.key === selectedDay,
                      clickable: !cell.future
                    }
                  ]"
                  :title="cellTitle(cell)"
                  :aria-label="cellTitle(cell)"
                  @click="selectDay(cell)"
                ></button>
              </div>
            </div>
          </div>
          <div class="legend">
            <span>少</span>
            <i class="cell level-0"></i>
            <i class="cell level-1"></i>
            <i class="cell level-2"></i>
            <i class="cell level-3"></i>
            <i class="cell level-4"></i>
            <span>多</span>
          </div>
        </div>
      </section>

      <!-- 选中的一天 -->
      <section v-if="selectedDay" class="block">
        <SectionHeading
          :title="friendlyDay(selectedDay)"
          :note="
            dayTracks.length
              ? `当天播放 ${dayEvents} 次 · 留下 ${dayTracks.length} 首`
              : '这一天没有播放记录'
          "
          :action="dayTracks.length ? '回到这一天' : undefined"
          @action="rewindToDay(selectedDay)"
        />
        <SongList v-if="dayTracks.length" :tracks="dayTracks" show-album />
        <p v-else class="hint">没有留下任何播放记录 —— 选一格颜色更深的看看。</p>
      </section>
      <p v-else class="hint pick-hint">点日历上的任意一格，看看那天你听了什么。</p>
    </template>

    <!-- 空降过场 -->
    <Teleport to="body">
      <Transition name="travel">
        <div v-if="traveling" class="travel-overlay">
          <div class="travel-card">
            <span class="travel-icon"><AppIcon name="rewind" :size="30" /></span>
            <p class="travel-caption">正在穿越…</p>
            <p class="travel-date">{{ travelTarget ? friendlyDay(travelTarget) : '' }}</p>
          </div>
        </div>
      </Transition>
    </Teleport>

    <p class="footnote">
      <AppIcon name="info" :size="13" /> 时光机只记录「哪天播过哪首」，删除曲目不会重写历史；
      日志上限 8000 条，超出后最早的先淡出。
    </p>
  </section>
</template>

<style scoped>
.page-head {
  display: flex;
  gap: 16px;
  align-items: flex-end;
  justify-content: space-between;
  margin-bottom: 26px;
}
.page-head h1 {
  color: var(--text-1);
  font-size: 40px;
  font-weight: 600;
  letter-spacing: -0.02em;
}
.page-head p {
  margin-top: 6px;
  color: var(--text-2);
  font-size: 15px;
}
.travel-button {
  display: inline-flex;
  gap: 8px;
  align-items: center;
  height: 40px;
  padding: 0 20px;
  border: none;
  border-radius: var(--r-pill);
  color: var(--on-brand);
  background: var(--brand);
  font-size: 14px;
  font-weight: 550;
  transition:
    background var(--dur-1) ease,
    transform var(--dur-1) var(--ease);
}
.travel-button:hover:not(:disabled) {
  background: var(--brand-hover);
  transform: translateY(-1px);
}
.travel-button:disabled {
  opacity: 0.55;
}

.empty {
  display: grid;
  padding: 72px 24px;
  place-items: center;
  border: 1px dashed var(--hairline);
  border-radius: var(--r-lg);
  background: var(--surface-soft);
  text-align: center;
}
.empty-icon {
  display: grid;
  width: 64px;
  height: 64px;
  place-items: center;
  border: 1px solid var(--hairline);
  border-radius: 50%;
  color: var(--brand);
  margin-bottom: 16px;
}
.empty p {
  color: var(--text-1);
  font-size: 17px;
  font-weight: 600;
}
.empty small {
  max-width: 320px;
  margin-top: 8px;
  color: var(--text-3);
  font-size: 13px;
  line-height: 1.7;
}

.stats {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: 12px;
}
.stat {
  display: flex;
  flex-direction: column;
  gap: 4px;
  padding: 18px 20px;
  border-radius: var(--r-lg);
  background: var(--surface);
  box-shadow: var(--shadow-1);
}
.stat strong {
  overflow: hidden;
  color: var(--text-1);
  font-size: 26px;
  font-weight: 600;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.stat span {
  overflow: hidden;
  color: var(--text-3);
  font-size: 13px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.block {
  margin-top: 40px;
}

/* ------------------------------ 热力图 ------------------------------ */
.heatmap-wrap {
  padding: 20px 22px 16px;
  border-radius: var(--r-lg);
  background: var(--surface);
  box-shadow: var(--shadow-1);
}
.heatmap {
  display: flex;
  gap: 8px;
  overflow-x: auto;
}
.weekday-rail {
  display: flex;
  flex: 0 0 auto;
  flex-direction: column;
  gap: 4px;
  padding-top: 18px;
}
.weekday-rail small {
  display: grid;
  height: var(--cell, 15px);
  width: 14px;
  place-items: center;
  color: var(--text-3);
  font-size: 10px;
}
.heatmap-grid {
  display: flex;
  gap: 4px;
}
.heatmap-col {
  display: flex;
  flex-direction: column;
  gap: 4px;
}
.month-label {
  display: block;
  height: 14px;
  min-width: 30px;
  color: var(--text-3);
  font-size: 10.5px;
  white-space: nowrap;
}
.cell {
  width: 15px;
  height: 15px;
  flex: 0 0 auto;
  border: none;
  border-radius: 4px;
  background: var(--wash-1);
  padding: 0;
}
.cell.clickable {
  cursor: pointer;
  transition:
    transform var(--dur-1) var(--ease),
    box-shadow var(--dur-1) ease;
}
.cell.clickable:hover {
  transform: scale(1.25);
  box-shadow: 0 0 0 1px var(--brand-ring);
}
.cell.level-future {
  background: transparent;
}
.cell.level-1 {
  background: color-mix(in srgb, var(--brand) 30%, transparent);
}
.cell.level-2 {
  background: color-mix(in srgb, var(--brand) 55%, transparent);
}
.cell.level-3 {
  background: color-mix(in srgb, var(--brand) 80%, transparent);
}
.cell.level-4 {
  background: var(--brand);
}
.cell.today {
  outline: 1.5px solid var(--brand-ring);
  outline-offset: 1px;
}
.cell.selected {
  box-shadow:
    0 0 0 2px var(--surface),
    0 0 0 4px var(--brand);
}
.legend {
  display: flex;
  gap: 5px;
  align-items: center;
  justify-content: flex-end;
  margin-top: 14px;
}
.legend span {
  color: var(--text-3);
  font-size: 11px;
}
.legend .cell {
  width: 11px;
  height: 11px;
  pointer-events: none;
}

.hint {
  margin-top: 12px;
  color: var(--text-3);
  font-size: 13px;
}
.pick-hint {
  margin-top: 28px;
}

/* ------------------------------ 空降过场 ------------------------------ */
.travel-overlay {
  position: fixed;
  z-index: 80;
  display: grid;
  place-items: center;
  inset: 0;
  background: rgba(8, 10, 16, 0.62);
  backdrop-filter: blur(6px);
}
.travel-card {
  display: grid;
  padding: 36px 52px;
  place-items: center;
  border: 1px solid var(--hairline);
  border-radius: var(--r-xl);
  background: var(--surface);
  box-shadow: var(--shadow-overlay);
  animation: travel-in 520ms var(--ease);
}
@keyframes travel-in {
  from {
    opacity: 0;
    transform: scale(0.82) rotate(-3deg);
  }
  60% {
    transform: scale(1.04) rotate(1deg);
  }
  to {
    opacity: 1;
    transform: scale(1) rotate(0deg);
  }
}
.travel-icon {
  display: grid;
  width: 66px;
  height: 66px;
  place-items: center;
  border: 1px solid var(--hairline);
  border-radius: 50%;
  color: var(--brand);
  animation: travel-spin 900ms linear infinite;
}
@keyframes travel-spin {
  to {
    transform: rotate(-360deg);
  }
}
.travel-caption {
  margin-top: 14px;
  color: var(--text-2);
  font-size: 13px;
  letter-spacing: 0.2em;
}
.travel-date {
  margin-top: 6px;
  color: var(--text-1);
  font-family: var(--font-display);
  font-size: 24px;
  font-weight: 650;
}
.travel-enter-active,
.travel-leave-active {
  transition: opacity 220ms ease;
}
.travel-enter-from,
.travel-leave-to {
  opacity: 0;
}

.footnote {
  display: flex;
  gap: 6px;
  align-items: center;
  margin-top: 40px;
  padding-top: 18px;
  border-top: 1px solid var(--divider);
  color: var(--text-3);
  font-size: 12px;
}

@media (prefers-reduced-motion: reduce) {
  .travel-card,
  .travel-icon {
    animation: none;
  }
}
</style>
