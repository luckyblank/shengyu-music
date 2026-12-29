# 未完成工作清单（2026-09-28）

> 背景：本轮进行了两项改造。
> ① **市面亮点功能**（歌词在线匹配 / Crossfade / 私密收听）——已完成并经过运行时验证；
> ② **上游全部换国内源**（在线音乐与歌词 → 网易云公开接口，电台 → 央广 CNR 直播流）——代码与文档已同步，lint/build 和直连接口检查通过；Electron 内的完整交互验证仍待完成。
>
> 本文档记录本轮改造的完成状态与尚待 Electron 窗口验证的项目。

## 当前状态快照

| 项 | 状态 |
| ---- | ---- |
| 主进程 netease.ts / radio.ts / media-protocol.ts / state-store.ts | ✅ 已完成 |
| shared/ipc.ts / preload / CSP（index.html） | ✅ 已完成 |
| 渲染层 online / radio store、ChartsView / RadioView / DiscoverView / DailyView / useSearchDiscovery | ✅ 已完成 |
| hls.js 集成（MediaSource HLS 分支） | ✅ 代码完成，**Electron 内未运行验证** |
| 设置页排版优化（两列网格 → CSS columns 密排） | ✅ 截图已验收，卡片密排无大片留白 |
| typecheck（node + web） | ✅ 通过 |
| ESLint | ✅ `npm run lint` 通过 |
| 构建 | ✅ `npm run build` 通过 |
| Electron 内端到端验证 | ⬜ 未完成（运行环境无可控 Electron 窗口；见第一节与 `dev-verify.log`） |
| 文档同步 | ✅ README、功能矩阵与 IPC 契约已更新 |

---

## 一、必须完成（阻塞使用与发版）

### 1. 运行时验证：国内源全链路（当前只完成直连接口检查）

`npm run lint` → `npm run build` → 全新启动 `npm run dev`，按清单逐项验证（项目惯例：验证日志留存 `dev-verify.log`，渲染层日志前缀 `[renderer]`）：

已完成的可行检查：`curl --noproxy '*'` 直连网易云榜单、播放地址、歌词接口与 CNR HLS 清单均返回 HTTP 200；飙升榜返回 100 首，100 个播放地址中 50 个有外链；网易云 CDN 和 CNR 分段 Range 均返回 206；迁移函数用隔离样例通过；设置页截图已确认密排。`--noproxy` 绕过 HTTP 代理，但无法据此确认系统没有 VPN。

Electron 交互仍待补做：本轮 `npm run dev` 遇到已占用的 5173 端口并退到 5174；可访问的浏览器预览没有 Electron preload 的 `window.shengyu`，无法代替 Electron 内播放、IPC、HLS 与 `[renderer]` 日志检查。详细输出见 `dev-verify.log`。

- [ ] **榜单**：排行榜页默认「飙升榜」能加载出曲目（目标 ≥ 10 首）；切热歌榜 / 说唱榜 / ACG 榜均正常；控制台出现 `[online] 榜单 <id> 加载完成：N 首，过滤 M`
- [ ] **播放**：双击榜单曲目真实出声；进度条可拖动（代理 Range 生效）；收藏、加入歌单、SMTC 浮窗正常
- [ ] **VIP 过滤**：榜单内任意一首点开都能播（`skipped` 计数 > 0 说明过滤生效，属预期）
- [ ] **电台 HLS**：电台页点任一频道（如音乐之声）出声；这是 hls.js + m3u8 重写代理的首跑，重点看控制台有无 hls.js 报错与 CSP 拦截
- [ ] **歌词自动匹配**：播放网易云曲目数秒内 Toast「已在线匹配《…》的歌词」，歌词面板逐行高亮
- [ ] **歌词手动搜索**：歌词面板空态 → 在线搜索「晴天 周杰伦」→ 结果列表 → 点击挂载
- [ ] **Crossfade**：本地曲目队列（或榜单连续播放）走到曲目结尾，控制台出现 `[engine] 交叉淡入淡出：开始衔接 → …` 与 `过渡完成`
- [x] **旧数据迁移**：隔离样例验证 Audius 曲目、队列/收藏/历史引用、旧内置歌单及 `followedHosts` 均被清理，网易云数据与其他设置保留
- [x] **设置页排版**：截图确认卡片密排，无大片留白

### 2. 内置歌单死引用（已完成）

已从 `defaultPlaylists` 删除两张依赖旧在线曲目的 CC 歌单，并在状态迁移时删除旧存档中的 `p-online-1` / `p-online-2` 副本，避免它们随持久化状态重新出现。

### 3. 文档同步（三份，已完成）

- [x] `README.md`：功能与 v1.6.0 条目更新为网易云榜单/歌词、CNR HLS，并补充公开接口稳定性限制。
- [x] `docs/product/feature-matrix.md`：更新 A10/A14/A21/A97-A98 与热度语义，新增国内化上游条目和当前限制。
- [x] `docs/tech/ipc-contract.md`：同步 chartKey、歌词 trackId、静态 radio 通道与 `AppState.settings` 字段。

---

## 二、建议完成（不阻塞，质量项）

### 4. 过时注释清理（已完成）

在线歌词注释已改为网易云；发现页分组与电台速览改为 CNR 语义；主播字段与关注 UI 一并移除。

### 5. `followedHosts` 功能残骸（已完成）

已彻底移除 store 字段、IPC 类型、hydrate 与关注操作、空主播区块和聚合函数；状态迁移会剔除旧 `followedHosts` 键。

### 6. 听歌报告的流派统计停止增长（已完成）

网易云榜单无流派字段；报告页在没有流派样本时说明此限制，本地曲目自带的标签仍会计入，没有把榜单名伪装成音乐流派。

### 7. 搜索热搜榜的「热度」语义变化（已完成）

网易云 `pop` 按 0–100 热度展示；搜索热度、前二「爆」与最佳匹配 HOT 的文案/规则均已同步，不再把 `pop` 称为播放量。

### 8. 网易云公开接口的稳定性预案（已同步到 README）

README 已说明匿名接口无官方保障、VIP/无外链会过滤、签名 URL 有过期时间、接口限频或变更时需要重试，以及 CNR 静态频道清单与节目表限制。

---

## 三、验证方式备忘（同第一节，供单独执行）

```bash
npm run lint          # 已通过
npm run build         # 已通过（含双侧类型检查）
npm run dev           # 已尝试启动；Electron 内的交互项仍待可控窗口验证
```

重点回归（本轮动过的公共链路，旧行为不能破）：

- 本地文件导入 / 播放 / 歌词侧车（`.lrc`）
- 桌面歌词窗、迷你窗（`player:sync` 广播链路未动，理论无影响）
- 睡眠定时器、均衡器、音效（音频图只加了 per-source volume，其余未动）
- 搜索浮层 / 结果页七页签（`useSearchDiscovery` 的流派表已改为内联旧表）

以上 Electron 交互回归在当前会话尚未执行；开发服务器和直连接口结果见 `dev-verify.log`。
