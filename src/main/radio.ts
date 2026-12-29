import type { RadioChannel, RadioChannelsResult } from '../shared/ipc'
import { MEDIA_SCHEME } from '../shared/ipc'

/**
 * 声音频道：央广 CNR 国家广播的公开 HLS 直连流（国内直连，无需任何代理工具）。
 *
 * 频道清单是**人工精选的静态表**（来源为 CNR 官方直播流的固定地址，逐条实测可播）：
 *  - 国家广播没有公开的「在线人数 / 主播 / 节目单」接口，相关字段一律留空，
 *    UI 据此隐藏对应模块 —— 不编造数字，也不虚构节目；
 *  - 上游只提供 HLS（m3u8 + ts 段），`<audio>` 播不了，由主进程代理并重写播放列表，
 *    渲染层用 hls.js 经 shengyu-media://radio/ 加载（见 media-protocol.ts）；
 *  - 频道可用性随上游波动，加载失败走统一错误与重试。
 */

interface CnrChannelSpec {
  code: string
  title: string
  description: string
  genre: string
  genres: string[]
}

/** 官方频道名与简介按 CNR 公开介绍收录；分组是编辑决策（音乐 / 乡土 / 生活）。 */
const CNR_CHANNELS: CnrChannelSpec[] = [
  {
    code: 'zgzs',
    title: '音乐之声',
    description: 'MusicRadio 音乐之声 · 全天候流行音乐调频',
    genre: '音乐',
    genres: ['音乐', '流行']
  },
  {
    code: 'dszs',
    title: '都市之声',
    description: '都市之声 · 聆听城市的声音',
    genre: '生活',
    genres: ['生活', '都市']
  },
  {
    code: 'mzzs',
    title: '民族之声',
    description: '民族之声 · 多民族音乐的百花园',
    genre: '音乐',
    genres: ['音乐', '民族']
  },
  {
    code: 'zhzs',
    title: '中华之声',
    description: '中华之声 · 面向港澳台同胞与海外侨胞的华语广播',
    genre: '乡土',
    genres: ['乡土', '华语']
  },
  {
    code: 'szzs',
    title: '神州之声',
    description: '神州之声 · 方言与乡音的空中桥梁',
    genre: '乡土',
    genres: ['乡土', '方言']
  },
  {
    code: 'xgzs',
    title: '香港之声',
    description: '香港之声 · 粤语广播，一湾珠江连两地',
    genre: '乡土',
    genres: ['乡土', '粤语']
  },
  {
    code: 'lnzs',
    title: '老年之声',
    description: '老年之声 · 怀旧金曲与贴心陪伴',
    genre: '生活',
    genres: ['生活', '怀旧']
  }
]

const GROUP_ORDER = ['音乐', '乡土', '生活']

/** 把官方流地址编成经主进程代理的协议地址（m3u8 重写 + 段转发都走它）。 */
export function toRadioProxyUrl(code: string): string {
  const target = `http://ngcdn001.cnr.cn/live/${code}/index.m3u8`
  return `${MEDIA_SCHEME}://radio/?u=${Buffer.from(target, 'utf8').toString('base64url')}`
}

/**
 * 组装频道目录。
 *
 * 与榜单不同，这里是静态精选表 —— 不需要网络请求，也不会因为上游接口波动而整页报错；
 * 保留 async 签名与「重试」入口，未来接入动态目录时调用方无需改动。
 */
export async function fetchRadioChannels(): Promise<RadioChannelsResult> {
  const channels: RadioChannel[] = CNR_CHANNELS.map((item) => ({
    id: `cnr-${item.code}`,
    title: item.title,
    description: item.description,
    genre: item.genre,
    genres: item.genres,
    // 国家广播没有公开的在线人数与主播数据：留空，UI 据此隐藏对应模块
    dj: '',
    listeners: 0,
    coverUrl: '',
    url: toRadioProxyUrl(item.code),
    lastPlaying: ''
  }))

  const groups = GROUP_ORDER.map((name) => ({
    name,
    channels: channels.filter((channel) => channel.genre === name)
  })).filter((group) => group.channels.length > 0)

  return {
    updatedAt: Date.now(),
    totalListeners: 0,
    groups,
    channels
  }
}
