import { computed, ref } from 'vue'
import type { RadioChannel, RadioChannelsResult } from '@shared/ipc'
import type { Track } from '../types/music'
import { photoCover } from '../data/catalog'

/**
 * 声音频道 store：央广 CNR 国家广播的公开 HLS 频道（国内直连）。
 *
 * 目录是主进程里的静态精选表（main/radio.ts），无在线人数/主播维度，
 * 加载不依赖网络请求；音频经 shengyu-media://radio/ 代理（m3u8 重写 + 段转发），
 * 渲染层用 hls.js 挂 MSE 播放。
 */

const result = ref<RadioChannelsResult | null>(null)
export const radioLoading = ref(false)
export const radioError = ref<string | null>(null)

export const radioGroups = computed(() => result.value?.groups ?? [])
export const radioChannels = computed(() => result.value?.channels ?? [])
export const radioTotalListeners = computed(() => result.value?.totalListeners ?? 0)
export const radioUpdatedAt = computed(() => result.value?.updatedAt ?? 0)

export async function loadRadioChannels(force = false): Promise<void> {
  if (!force && result.value) return
  radioLoading.value = true
  radioError.value = null
  try {
    result.value = await window.shengyu.fetchRadioChannels()
    console.log(`[radio] 频道目录加载完成：${result.value.channels.length} 个频道（CNR 国家广播）`)
  } catch (error) {
    radioError.value = (error as Error).message || '电台目录加载失败'
    console.error('[radio] 频道目录加载失败', error)
  }
}

/**
 * 频道 → 播放器曲目。
 *
 * hls 标记让 media-source 走 hls.js + MSE 分支：上游是 m3u8，直接喂 <audio> 播不了。
 * MSE 的数据来自带 ACAO 头的本地代理，因此能进 Web Audio 图出真实频谱 —— 这一点
 * 反而优于旧的 icecast 直连方案（那条路只能降级直连、没有频谱）。
 */
export const radioChannelToTrack = (channel: RadioChannel): Track => ({
  id: channel.id,
  title: channel.title,
  artist: channel.description || '国家广播',
  album: channel.genre,
  duration: 0,
  cover: channel.coverUrl ? { kind: 'url', url: channel.coverUrl } : photoCover('night'),
  origin: 'radio',
  format: 'RADIO',
  url: channel.url,
  cors: false,
  hls: true
})
