<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import AppIcon from './AppIcon.vue'
import { demoLyrics } from '../data/catalog'
import { parseLrc } from '../services/lrc'
import { trackById, customLyrics } from '../stores/library'
import * as player from '../stores/player'
import * as ui from '../stores/ui'
import { localDayKey } from '../utils/format'
import type { CoverVariant, LyricLine, Track } from '../types/music'

/**
 * 歌词海报弹窗：把一句歌词 + 封面色/内置渐变画成 1080×1440 的分享卡。
 *
 * 封面只有两类来源，都要保证 canvas 不被污染（否则导出 PNG 直接抛错）：
 *  - variant 封面：本就是 CSS 渐变，直接按同一组色标画到 canvas；
 *  - url 封面：file:// 与 shengyu-media:// 画进画布会污染，经主进程转 dataURL；
 *    转不出（开发态 http 资源 / 网络失败）就回落到变体渐变。
 */

const track = computed<Track | null>(() =>
  ui.posterTrackId.value ? trackById(ui.posterTrackId.value) ?? null : player.currentTrack.value
)

const emit = defineEmits<{ close: [] }>()

/* ------------------------------ 歌词加载 ------------------------------ */

const lines = ref<LyricLine[]>([])
const loadingLyrics = ref(false)

const formatStamp = (ms: number): string => {
  const minutes = Math.floor(ms / 60000)
  const seconds = ((ms % 60000) / 1000).toFixed(2)
  return `${String(minutes).padStart(2, '0')}:${seconds.padStart(5, '0')}`
}

watch(
  () => track.value?.id,
  async (id) => {
    lines.value = []
    if (!id || !track.value) return
    const current = track.value
    const custom = customLyrics.value[id]
    if (custom) {
      lines.value = parseLrc(custom).lines
      return
    }
    if (current.origin === 'demo') {
      const builtin = demoLyrics[id]
      if (builtin) {
        lines.value = parseLrc(
          builtin.lines.map(([time, text]) => `[${formatStamp(time)}]${text}`).join('\n'),
          true
        ).lines
      }
      return
    }
    if (!current.lyricsPath) return
    loadingLyrics.value = true
    try {
      const text = await window.shengyu.readLyrics(current.lyricsPath)
      if (text) lines.value = parseLrc(text).lines
    } catch {
      /* 无歌词文件 */
    } finally {
      loadingLyrics.value = false
    }
  },
  { immediate: true }
)

/** 可引用的候选行（非空行） */
const candidates = computed<LyricLine[]>(() => lines.value.filter((line) => line.text.trim()))

/** 当前播放进度对应的行号（仅锚定曲目在播时用于预填） */
const activeCandidateIndex = computed(() => {
  if (track.value?.id !== player.currentId.value) return 0
  const positionMs = player.position.value * 1000
  let index = 0
  for (let i = 0; i < candidates.value.length; i += 1) {
    if (candidates.value[i].time <= positionMs) index = i
    else break
  }
  return index
})

const lyricText = ref('')
const candidateIndex = ref(0)

watch(
  [candidates, activeCandidateIndex],
  ([list, active]) => {
    if (!list.length) {
      lyricText.value = ''
      return
    }
    candidateIndex.value = Math.min(active, list.length - 1)
    lyricText.value = list[candidateIndex.value].text
  },
  { immediate: true }
)

const shiftLine = (delta: number): void => {
  const list = candidates.value
  if (!list.length) return
  candidateIndex.value = (candidateIndex.value + delta + list.length) % list.length
  lyricText.value = list[candidateIndex.value].text
}

/* ------------------------------ 配色主题 ------------------------------ */

interface PosterTheme {
  key: string
  label: string
  bg1: string
  bg2: string
  text: string
  accent: string
}

const THEMES: PosterTheme[] = [
  { key: 'ink', label: '曜夜', bg1: '#141922', bg2: '#0b0e14', text: '#eef1f6', accent: '#ff4d60' },
  {
    key: 'paper',
    label: '晨雾',
    bg1: '#f6efe3',
    bg2: '#e8d9c2',
    text: '#33302a',
    accent: '#d4562f'
  },
  {
    key: 'violet',
    label: '暮色',
    bg1: '#2a2140',
    bg2: '#171225',
    text: '#f3ecfa',
    accent: '#c9a7ff'
  },
  { key: 'moss', label: '苔原', bg1: '#1a2b22', bg2: '#0f1b15', text: '#ecf6ee', accent: '#a3c78f' }
]

const themeKey = ref('ink')
const coverColors = ref<{ bg1: string; bg2: string; accent: string } | null>(null)

const activeTheme = computed<PosterTheme>(() => {
  if (themeKey.value === 'cover' && coverColors.value) {
    return { key: 'cover', label: '封面色', ...coverColors.value, text: '#f5f3ef' }
  }
  return THEMES.find((theme) => theme.key === themeKey.value) ?? THEMES[0]
})

/** 与 CoverArt 的六个变体渐变同一组色标，variant 封面直接画进海报 */
const VARIANT_GRADIENTS: Record<CoverVariant, [string, string, string]> = {
  ember: ['#ef6b4f', '#b93b30', '#3b1820'],
  tide: ['#3c9cab', '#236276', '#122e46'],
  moss: ['#97a86d', '#536440', '#253528'],
  violet: ['#8a7ca5', '#554d72', '#29263f'],
  sand: ['#d5aa72', '#9c704f', '#4a342d'],
  night: ['#6b798e', '#313b4c', '#171b25']
}

const variantFor = (seed: string): CoverVariant => {
  const keys = Object.keys(VARIANT_GRADIENTS) as CoverVariant[]
  let hash = 0
  for (const char of seed) hash = (hash * 31 + char.charCodeAt(0)) >>> 0
  return keys[hash % keys.length]
}

/* ------------------------------ 封面图像 ------------------------------ */

/** 封面以 dataURL 形式拿到（主进程转换），保证画布可导出；拿不到就画变体渐变 */
const coverImage = ref<HTMLImageElement | null>(null)
const coverDataUrl = ref<string | null>(null)

/**
 * 从封面小样里取主色：均值当底色，饱和度最高的一簇当点缀色。
 * 画布一旦被跨源图污染 getImageData 会抛错，此时放弃取色，不阻塞海报本身。
 */
const extractCoverColors = (image: HTMLImageElement): void => {
  try {
    const sample = document.createElement('canvas')
    sample.width = 24
    sample.height = 24
    const ctx = sample.getContext('2d', { willReadFrequently: true })
    if (!ctx) return
    ctx.drawImage(image, 0, 0, 24, 24)
    const { data } = ctx.getImageData(0, 0, 24, 24)
    let r = 0
    let g = 0
    let b = 0
    let bestSat = 0
    let accent: [number, number, number] = [255, 255, 255]
    for (let i = 0; i < data.length; i += 4) {
      const [pr, pg, pb] = [data[i], data[i + 1], data[i + 2]]
      r += pr
      g += pg
      b += pb
      const max = Math.max(pr, pg, pb)
      const min = Math.min(pr, pg, pb)
      const sat = max === 0 ? 0 : (max - min) / max
      if (sat > bestSat && max > 70) {
        bestSat = sat
        accent = [pr, pg, pb]
      }
    }
    const pixels = data.length / 4
    const mix = (value: number, factor: number): number =>
      Math.round(Math.min(255, Math.max(0, value * factor)))
    coverColors.value = {
      bg1: `rgb(${mix(r / pixels, 0.55)}, ${mix(g / pixels, 0.55)}, ${mix(b / pixels, 0.55)})`,
      bg2: `rgb(${mix(r / pixels, 0.16)}, ${mix(g / pixels, 0.16)}, ${mix(b / pixels, 0.18)})`,
      accent: `rgb(${accent[0]}, ${accent[1]}, ${accent[2]})`
    }
  } catch {
    coverColors.value = null
  }
}

const watchCoverId = (): void => {
  coverDataUrl.value = null
  coverImage.value = null
  coverColors.value = null
  const current = track.value
  if (!current || current.cover.kind !== 'url') return
  const url = current.cover.url
  void (async () => {
    try {
      const dataUrl = await window.shengyu.readPosterImage(url)
      if (dataUrl) coverDataUrl.value = dataUrl
    } catch {
      /* 主进程转换失败：回落渐变封面 */
    }
  })()
}

watch(() => track.value?.id, watchCoverId, { immediate: true })

watch(coverDataUrl, (dataUrl) => {
  if (!dataUrl) {
    coverImage.value = null
    return
  }
  const image = new Image()
  image.onload = () => {
    coverImage.value = image
    extractCoverColors(image)
    drawPoster()
  }
  image.src = dataUrl
})

/* ------------------------------ 画布绘制 ------------------------------ */

const W = 1080
const H = 1440
const canvasRef = ref<HTMLCanvasElement | null>(null)
const FONT_DISPLAY = '"LXGW WenKai Screen", "STKaiti", "KaiTi", serif'

const wrapText = (ctx: CanvasRenderingContext2D, text: string, maxWidth: number): string[] => {
  const output: string[] = []
  let line = ''
  for (const char of text) {
    if (char === '\n') {
      output.push(line)
      line = ''
      continue
    }
    if (ctx.measureText(line + char).width > maxWidth && line) {
      output.push(line)
      line = char
    } else {
      line += char
    }
  }
  if (line) output.push(line)
  return output
}

const roundRectPath = (
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  r: number
): void => {
  ctx.beginPath()
  ctx.moveTo(x + r, y)
  ctx.arcTo(x + w, y, x + w, y + h, r)
  ctx.arcTo(x + w, y + h, x, y + h, r)
  ctx.arcTo(x, y + h, x, y, r)
  ctx.arcTo(x, y, x + w, y, r)
  ctx.closePath()
}

const drawPoster = (): void => {
  const canvas = canvasRef.value
  if (!canvas || !track.value) return
  const ctx = canvas.getContext('2d')
  if (!ctx) return
  const theme = activeTheme.value

  // 背景：对角渐变 + 一圈装饰环
  const bg = ctx.createLinearGradient(0, 0, W, H)
  bg.addColorStop(0, theme.bg1)
  bg.addColorStop(1, theme.bg2)
  ctx.fillStyle = bg
  ctx.fillRect(0, 0, W, H)
  ctx.save()
  ctx.globalAlpha = 0.1
  ctx.strokeStyle = theme.accent
  ctx.lineWidth = 2
  ctx.beginPath()
  ctx.arc(W - 120, 140, 260, 0, Math.PI * 2)
  ctx.stroke()
  ctx.beginPath()
  ctx.arc(90, H - 170, 200, 0, Math.PI * 2)
  ctx.stroke()
  ctx.restore()

  // 封面：圆形照片（取到 dataURL）或变体渐变圆
  const coverY = 250
  const coverR = 170
  ctx.save()
  ctx.shadowColor = 'rgba(0,0,0,0.35)'
  ctx.shadowBlur = 44
  ctx.shadowOffsetY = 16
  const clipCover = (): void => {
    ctx.beginPath()
    ctx.arc(W / 2, coverY, coverR, 0, Math.PI * 2)
    ctx.closePath()
    ctx.clip()
  }
  if (coverImage.value) {
    const image = coverImage.value
    clipCover()
    const size = coverR * 2
    const ratio = image.width && image.height ? image.width / image.height : 1
    if (ratio >= 1) {
      const drawW = size * ratio
      ctx.drawImage(image, W / 2 - drawW / 2, coverY - size / 2, drawW, size)
    } else {
      const drawH = size / ratio
      ctx.drawImage(image, W / 2 - size / 2, coverY - drawH / 2, size, drawH)
    }
  } else {
    const stops = VARIANT_GRADIENTS[variantFor(track.value.id)]
    const coverGradient = ctx.createLinearGradient(
      W / 2 - coverR,
      coverY - coverR,
      W / 2 + coverR,
      coverY + coverR
    )
    coverGradient.addColorStop(0, stops[0])
    coverGradient.addColorStop(0.48, stops[1])
    coverGradient.addColorStop(1, stops[2])
    clipCover()
    ctx.fillStyle = coverGradient
    ctx.fillRect(W / 2 - coverR, coverY - coverR, coverR * 2, coverR * 2)
    // 中心高光，与 CoverArt 的 cover-core 呼应
    ctx.beginPath()
    ctx.arc(W / 2 - coverR * 0.3, coverY - coverR * 0.25, coverR * 0.12, 0, Math.PI * 2)
    ctx.fillStyle = 'rgba(255, 248, 235, 0.86)'
    ctx.fill()
  }
  ctx.restore()
  ctx.save()
  ctx.strokeStyle = 'rgba(255,255,255,0.18)'
  ctx.lineWidth = 1.5
  ctx.beginPath()
  ctx.arc(W / 2, coverY, coverR, 0, Math.PI * 2)
  ctx.stroke()
  ctx.restore()

  // 歌词主体：没有歌词时画一枚音符装饰，避免与下方曲目信息重复
  const lyric = lyricText.value.trim()
  ctx.textAlign = 'center'
  ctx.textBaseline = 'alphabetic'
  let wrapped: string[] = []
  if (lyric) {
    ctx.fillStyle = theme.text
    ctx.font = `600 60px ${FONT_DISPLAY}`
    wrapped = wrapText(ctx, lyric, W - 200).slice(0, 5)
  } else {
    ctx.save()
    ctx.globalAlpha = 0.55
    ctx.fillStyle = theme.accent
    ctx.font = `400 120px ${FONT_DISPLAY}`
    ctx.textBaseline = 'middle'
    ctx.fillText('♪', W / 2, 660)
    ctx.restore()
  }
  const lineHeight = 92
  const startY = 700 - (wrapped.length - 1) * (lineHeight / 2)
  wrapped.forEach((line, index) => {
    ctx.fillText(line, W / 2, startY + index * lineHeight)
  })

  // 分隔短线
  ctx.fillStyle = theme.accent
  const ruleY = lyric ? startY + wrapped.length * lineHeight - 56 : 748
  roundRectPath(ctx, W / 2 - 44, ruleY, 88, 6, 3)
  ctx.fill()

  // 曲目信息
  const infoY = lyric ? startY + wrapped.length * lineHeight + 34 : 812
  ctx.fillStyle = theme.text
  ctx.globalAlpha = 0.92
  ctx.font = `500 34px ${FONT_DISPLAY}`
  ctx.fillText(track.value.title, W / 2, infoY)
  ctx.globalAlpha = 0.6
  ctx.font = `400 26px ${FONT_DISPLAY}`
  ctx.fillText(track.value.artist, W / 2, infoY + 46)
  ctx.globalAlpha = 1

  // 品牌脚标
  ctx.globalAlpha = 0.45
  ctx.font = `400 22px ${FONT_DISPLAY}`
  ctx.fillText(`声屿音乐 · 歌词海报 · ${localDayKey()}`, W / 2, H - 90)
  ctx.globalAlpha = 1
}

watch([lyricText, activeTheme, coverImage], () => {
  drawPoster()
})

onMounted(() => {
  void document.fonts.load(`600 60px ${FONT_DISPLAY}`).then(drawPoster)
  drawPoster()
  document.addEventListener('keydown', onKeydown)
})
onBeforeUnmount(() => {
  document.removeEventListener('keydown', onKeydown)
})

const onKeydown = (event: KeyboardEvent): void => {
  if (event.key === 'Escape') emit('close')
}

/* ------------------------------ 导出 ------------------------------ */

const exporting = ref(false)

const toPngDataUrl = (): string | null => {
  const canvas = canvasRef.value
  if (!canvas) return null
  try {
    return canvas.toDataURL('image/png')
  } catch {
    return null
  }
}

const savePoster = async (): Promise<void> => {
  if (!track.value || exporting.value) return
  const dataUrl = toPngDataUrl()
  if (!dataUrl) {
    ui.toast('海报生成失败，请重试', 'error')
    return
  }
  exporting.value = true
  try {
    const result = await window.shengyu.savePoster(dataUrl, `声屿歌词海报·${track.value.title}`)
    if (result.ok && result.path) ui.toast(`海报已保存：${result.path}`, 'success')
    else if (!result.canceled) ui.toast(result.message ?? '保存失败', 'error')
  } finally {
    exporting.value = false
  }
}

const copyPoster = async (): Promise<void> => {
  const canvas = canvasRef.value
  if (!canvas || !track.value) return
  try {
    const blob = await new Promise<Blob | null>((resolve) => canvas.toBlob(resolve, 'image/png'))
    if (!blob) throw new Error('no blob')
    await navigator.clipboard.write([new ClipboardItem({ 'image/png': blob })])
    ui.toast('海报图片已复制到剪贴板', 'success')
  } catch {
    ui.toast('复制失败，试试「保存 PNG」', 'warning')
  }
}
</script>

<template>
  <Teleport to="body">
    <div class="poster-overlay" @click.self="emit('close')">
      <div class="poster-modal" role="dialog" aria-label="歌词海报">
        <header class="poster-head">
          <div>
            <span class="poster-kicker">歌词海报</span>
            <h2>{{ track ? `${track.title} — ${track.artist}` : '暂无曲目' }}</h2>
          </div>
          <button class="poster-close" aria-label="关闭海报" @click="emit('close')">
            <AppIcon name="close" :size="20" />
          </button>
        </header>

        <div v-if="track" class="poster-body">
          <div class="poster-preview">
            <canvas ref="canvasRef" width="1080" height="1440" class="poster-canvas"></canvas>
            <p class="preview-note">1080 × 1440 · 导出后可分享</p>
          </div>

          <div class="poster-controls">
            <label class="control-label" for="poster-lyric">歌词（可自由编辑）</label>
            <textarea
              id="poster-lyric"
              v-model="lyricText"
              class="lyric-input"
              rows="4"
              maxlength="120"
              placeholder="写一句想放上海报的话"
            ></textarea>
            <div class="lyric-shift">
              <button class="ghost-button" :disabled="candidates.length < 2" @click="shiftLine(-1)">
                <AppIcon name="chevron-up" :size="14" />上一句
              </button>
              <button class="ghost-button" :disabled="candidates.length < 2" @click="shiftLine(1)">
                <AppIcon name="chevron-down" :size="14" />下一句
              </button>
            </div>

            <label class="control-label">配色</label>
            <div class="swatches">
              <button
                v-for="theme in THEMES"
                :key="theme.key"
                class="swatch"
                :class="{ active: themeKey === theme.key }"
                :style="{
                  background: `linear-gradient(135deg, ${theme.bg1}, ${theme.bg2} 70%)`,
                  color: theme.text
                }"
                @click="themeKey = theme.key"
              >
                {{ theme.label }}
              </button>
              <button
                v-if="coverColors"
                class="swatch swatch-cover"
                :class="{ active: themeKey === 'cover' }"
                @click="themeKey = 'cover'"
              >
                封面色
              </button>
            </div>

            <div class="poster-actions">
              <button class="primary-button" :disabled="exporting" @click="savePoster">
                <AppIcon name="image" :size="15" />{{ exporting ? '正在保存…' : '保存 PNG' }}
              </button>
              <button class="ghost-button" @click="copyPoster">
                <AppIcon name="check" :size="15" />复制图片
              </button>
            </div>
            <p class="poster-hint">PNG 直接落盘到「图片」目录，也可先复制再粘贴给朋友。</p>
          </div>
        </div>
        <p v-else class="poster-empty">没有锚定的曲目 —— 先播一首歌再来做海报。</p>
      </div>
    </div>
  </Teleport>
</template>

<style scoped>
.poster-overlay {
  position: fixed;
  z-index: 72;
  display: grid;
  place-items: center;
  inset: 0;
  padding: 32px;
  background: rgba(8, 10, 16, 0.58);
  backdrop-filter: blur(8px);
}
.poster-modal {
  display: flex;
  width: min(880px, 96vw);
  max-height: min(86vh, 820px);
  flex-direction: column;
  border: 1px solid var(--line);
  border-radius: var(--r-xl);
  background: var(--surface);
  box-shadow: var(--shadow-overlay);
  animation: poster-in 240ms var(--ease);
}
@keyframes poster-in {
  from {
    opacity: 0;
    transform: translateY(14px) scale(0.98);
  }
  to {
    opacity: 1;
    transform: translateY(0) scale(1);
  }
}
.poster-head {
  display: flex;
  gap: 14px;
  align-items: center;
  justify-content: space-between;
  padding: 20px 24px 14px;
  border-bottom: 1px solid var(--hairline);
}
.poster-kicker {
  color: var(--brand);
  font-family: var(--font-mono);
  font-size: 10px;
  font-weight: 650;
  letter-spacing: 0.12em;
  text-transform: uppercase;
}
.poster-head h2 {
  overflow: hidden;
  margin-top: 4px;
  color: var(--text-1);
  font-size: 17px;
  font-weight: 600;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.poster-close {
  display: grid;
  width: 38px;
  height: 38px;
  flex: 0 0 auto;
  place-items: center;
  border: 1px solid var(--hairline);
  border-radius: var(--r-md);
  color: var(--text-soft);
  background: var(--wash-1);
  transition:
    color 150ms ease,
    background 150ms ease;
}
.poster-close:hover {
  color: var(--paper-100);
  background: var(--accent);
}

.poster-body {
  display: grid;
  grid-template-columns: minmax(0, 320px) minmax(0, 1fr);
  gap: 26px;
  padding: 22px 24px 24px;
  overflow-y: auto;
}
.poster-preview {
  min-width: 0;
}
.poster-canvas {
  display: block;
  width: 100%;
  border-radius: var(--r-lg);
  box-shadow: var(--shadow-pop);
}
.preview-note {
  margin-top: 10px;
  color: var(--text-3);
  font-family: var(--font-mono);
  font-size: 11px;
  text-align: center;
}

.poster-controls {
  display: flex;
  min-width: 0;
  flex-direction: column;
}
.control-label {
  margin-bottom: 8px;
  color: var(--text-3);
  font-size: 12.5px;
}
.lyric-input {
  padding: 12px 14px;
  border: 1px solid var(--hairline);
  border-radius: var(--r-md);
  color: var(--text-1);
  background: var(--wash-1);
  font-family: var(--font-display);
  font-size: 15px;
  line-height: 1.8;
  resize: vertical;
}
.lyric-input:focus {
  outline: none;
  border-color: var(--brand-ring);
}
.lyric-shift {
  display: flex;
  gap: 10px;
  margin: 10px 0 18px;
}
.swatches {
  display: flex;
  flex-wrap: wrap;
  gap: 10px;
  margin-bottom: 20px;
}
.swatch {
  height: 34px;
  padding: 0 16px;
  border: 1px solid var(--hairline);
  border-radius: var(--r-pill);
  font-size: 12.5px;
  transition:
    transform var(--dur-1) var(--ease),
    box-shadow var(--dur-1) ease;
}
.swatch:hover {
  transform: translateY(-1px);
}
.swatch.active {
  border-color: var(--brand);
  box-shadow: 0 0 0 1px var(--brand);
}
.swatch-cover {
  border: 1px dashed var(--hairline);
  color: var(--text-2);
  background: var(--wash-2);
}

.poster-actions {
  display: flex;
  gap: 12px;
  align-items: center;
}
.primary-button,
.ghost-button {
  display: inline-flex;
  gap: 7px;
  align-items: center;
  height: 38px;
  padding: 0 18px;
  border-radius: var(--r-pill);
  font-size: 13.5px;
  transition:
    background var(--dur-1) ease,
    color var(--dur-1) ease,
    transform var(--dur-1) var(--ease);
}
.primary-button {
  border: none;
  color: var(--on-brand);
  background: var(--brand);
}
.primary-button:hover:not(:disabled) {
  background: var(--brand-hover);
  transform: translateY(-1px);
}
.primary-button:disabled {
  opacity: 0.6;
}
.ghost-button {
  border: 1px solid var(--hairline);
  color: var(--text-2);
  background: transparent;
}
.ghost-button:hover:not(:disabled) {
  color: var(--text-1);
  background: var(--wash-2);
}
.ghost-button:disabled {
  opacity: 0.45;
}
.poster-hint {
  margin-top: 12px;
  color: var(--text-3);
  font-size: 12px;
}

@media (max-width: 760px) {
  .poster-body {
    grid-template-columns: minmax(0, 1fr);
  }
  .poster-preview {
    max-width: 300px;
    margin: 0 auto;
  }
}
.poster-empty {
  padding: 56px 24px;
  color: var(--text-3);
  font-size: 14px;
  text-align: center;
}
</style>
