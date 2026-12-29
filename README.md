<p align="center"><img src="resources/icon.png" width="72" height="72" alt=""></p>
<h1 align="center">声屿音乐</h1>

<p align="center">Windows 桌面音乐播放器　·　Rust 2.2.3</p>
<p align="center">
  <a href="#快速开始">快速开始</a>　·
  <a href="docs/screenshots/README.md">26 张实机截图</a>　·
  <a href="https://github.com/luckyblank/shengyu-music/tree/feat/rust-desktop">Rust 源码</a>　·
  <a href="README.electron.md">Electron 版</a>
</p>

<picture>
  <source media="(prefers-color-scheme: light)" srcset="docs/screenshots/fullscreen-idle-light.png">
  <img src="docs/screenshots/fullscreen-idle-dark.png" width="100%" alt="声屿音乐全屏播放页，左侧黑胶唱片，右侧同步歌词，控制栏和退出按钮已自动隐藏">
</picture>

<p align="center"><a href="docs/screenshots/fullscreen-idle-light.png">晨海 · 明亮全屏</a>　 /　 <a href="docs/screenshots/fullscreen-idle-dark.png">夜景 · 深色全屏</a>　 /　 <a href="docs/screenshots/README.md#沉浸播放与迷你窗口">查看播放控件</a></p>

把音乐文件拖进窗口，点左下角的唱片，就能一边听歌一边看同步歌词。想重听某一句，直接点那行歌词。把鼠标移到播放栏上沿，可以先预览时间，再点击或拖动进度条。

## 快速开始

本页展示的是 [Rust 原生版](https://github.com/luckyblank/shengyu-music/tree/feat/rust-desktop)。默认分支 `main` 保留 Electron 源码，启动旧版请看 [Electron 开发说明](README.electron.md#开发)。

已有安装包时，运行 `ShengyuMusic-Setup-2.2.3-x64.exe`，在「目标文件夹」中选择安装目录。向导按安装步骤同步更新进度条和百分比。使用便携版时直接打开 `shengyu.exe`。可执行文件由下方的构建脚本生成。

在 Windows 上安装 Git、稳定版 Rust 和配套的 C++ 链接工具后，用 PowerShell 从源码启动。

```powershell
git clone --branch feat/rust-desktop --single-branch https://github.com/luckyblank/shengyu-music.git shengyu-music-rust
cd shengyu-music-rust
.\start.bat -BuildOnly
.\dist\shengyu.exe
```

需要打包、升级或迁移旧曲库时，请参阅 [Windows 安装与运行](https://github.com/luckyblank/shengyu-music/blob/feat/rust-desktop/README.md#windows-安装与运行)、[数据迁移](https://github.com/luckyblank/shengyu-music/blob/feat/rust-desktop/README.md#数据迁移) 和 [功能验收清单](https://github.com/luckyblank/shengyu-music/blob/feat/rust-desktop/docs/product/rust-migration.md)。

## 界面预览

| 发现音乐 | 每日推荐 |
| --- | --- |
| [![发现音乐，主题推荐与歌单](docs/screenshots/discover.png)](docs/screenshots/discover.png) | [![每日推荐，精选歌曲与分组入口](docs/screenshots/daily.png)](docs/screenshots/daily.png) |
| **进度预览** | **听歌报告** |
| [![明亮主题下的全宽进度条和时间预览](docs/screenshots/progress-light.png)](docs/screenshots/progress-light.png) | [![听歌报告中的收听时长与常听音乐人](docs/screenshots/report.png)](docs/screenshots/report.png) |

[查看全部 26 张实机图](docs/screenshots/README.md)　·　[搜索音乐](docs/screenshots/README.md#搜索音乐)　·　[曲库与队列](docs/screenshots/README.md#曲库与播放队列)　·　[歌词与歌曲操作](docs/screenshots/README.md#歌词与歌曲操作)

截图来自 Windows 客户端，使用独立的演示曲库、搜索历史和听歌记录。

## 常用操作

| 想做什么 | 操作 |
| --- | --- |
| 找歌 | 按 `Ctrl+K` 输入关键词。回车搜索曲库，`Ctrl+Enter` 搜网易云。按 `Esc` 或点击遮罩可收起搜索。 |
| 切换播放页 | 点左下角唱片或按 `N`。按住播放页顶部中央的空白区可移动窗口，点左上角的向下箭头返回。 |
| 全屏看歌词 | 按 `F11` 进入全屏。静置约 3 秒后，底栏和左上角的退出按钮一起淡出。在窗口内移动鼠标即可唤出。按 `Esc` 可直接退出全屏，有弹窗时会先关闭弹窗。 |
| 跳到某一句 | 用滚轮、触控板或鼠标拖动歌词，点击带时间的歌词定位。点「回到当前」恢复跟随。 |
| 调整播放进度 | 在底栏上沿悬停预览时间，点击跳转或拖动后松手。直播不支持定位。 |
| 切换主题 | 点顶栏的太阳或月亮。播放背景、弹窗、迷你窗口和桌面歌词都会跟随主题变化。 |
| 从任务栏切歌 | 将鼠标移到任务栏的声屿音乐图标上，在缩略图下方点「上一首」「播放 / 暂停」或「下一首」。图标颜色跟随 Windows 系统主题。 |

## 音源与歌词

- 可导入本地文件或文件夹，读取音频标签、封面和同名 LRC。歌曲缺少歌词时可以自动匹配，也可以手动选择版本并校准时间。
- 中文精选和抖音热歌选辑提供曲目信息和概念封面。程序内置六首合成试听，仓库未附带精选歌曲的商业录音。在线曲目能否播放取决于来源、地区、权限和网络。
- 开启「私密收听」后，播放器暂停记录最近播放、听歌统计和搜索历史，并暂停自动匹配歌词。主动搜索和在线播放仍会联网。详见 [音源、歌词和隐私](https://github.com/luckyblank/shengyu-music/blob/feat/rust-desktop/README.md#音源歌词和隐私)。

## 开发文档

- [Rust 原生版构建与测试](https://github.com/luckyblank/shengyu-music/blob/feat/rust-desktop/README.md#开发验证)
- [Electron 版功能、构建方式和更新记录](README.electron.md)
- [早期产品原型](docs/product/prototypes/README.md)
