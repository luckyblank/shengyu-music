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

当前分支是 Windows 原生版 `feat/rust-desktop`。

已有安装包时，运行 `ShengyuMusic-Setup-2.2.3-x64.exe`，在「目标文件夹」中选择安装目录。向导按安装步骤同步更新进度条和百分比。使用便携版时直接打开 `shengyu.exe`。可执行文件由下方的构建脚本生成。

在 Windows 上安装 Git、稳定版 Rust 和配套的 C++ 链接工具后，用 PowerShell 从源码启动。

```powershell
git clone --branch feat/rust-desktop --single-branch https://github.com/luckyblank/shengyu-music.git shengyu-music-rust
cd shengyu-music-rust
.\start.bat -BuildOnly
.\dist\shengyu.exe
```

安装包构建方法、升级和数据目录见下方的 [Windows 安装与运行](#windows-安装与运行) 和 [数据迁移](#数据迁移)。

## 界面预览

| 发现音乐 | 每日推荐 |
| --- | --- |
| [![发现音乐，主题推荐与歌单](docs/screenshots/discover.png)](docs/screenshots/discover.png) | [![每日推荐，精选歌曲与分组入口](docs/screenshots/daily.png)](docs/screenshots/daily.png) |
| **进度预览** | **听歌报告** |
| [![明亮主题下的全宽进度条和时间预览](docs/screenshots/progress-light.png)](docs/screenshots/progress-light.png) | [![听歌报告中的收听时长与常听音乐人](docs/screenshots/report.png)](docs/screenshots/report.png) |

[查看全部 26 张实机图](docs/screenshots/README.md)　·　[搜索音乐](docs/screenshots/README.md#搜索音乐)　·　[曲库与队列](docs/screenshots/README.md#曲库与播放队列)　·　[歌词与歌曲操作](docs/screenshots/README.md#歌词与歌曲操作)

截图来自 Windows 客户端，使用独立的演示曲库、搜索历史和听歌记录。

## Windows 安装与运行

双击 `ShengyuMusic-Setup-2.2.3-x64.exe`，点击「下一步」，在「目标文件夹」中输入路径或点「浏览」换盘，例如 `D:\Apps\声屿音乐`。选择是否创建桌面和开始菜单快捷方式，然后点「安装」。默认安装在 `%LOCALAPPDATA%\Programs\Shengyu Music`，只为当前 Windows 用户注册。请使用自己的可写目录，避免和便携版混放。

升级时先退出播放器，安装向导会沿用原目录。旧版安装程序创建并指向当前安装目录的桌面和开始菜单快捷方式会更名为「声屿音乐」。如有指向其他程序的同名快捷方式，安装程序会保留它。更换安装位置时，从 Windows「设置 → 应用」卸载后重新选择目录。个人曲库、播放记录、歌词和源文件会保留。

启动时，主窗口会在所在显示器的可用区域居中，避开任务栏。屏幕较小时窗口会按比例缩小。打开后可从标题栏空白处移动窗口，退出全屏或从托盘恢复时保留原位置。

便携版可直接打开 `dist\shengyu.exe` 或双击 `start.vbs`。想查看启动提示时使用 `start.bat`。程序会在独立目录保存数据。命令行参数支持音频文件、歌词文件和文件夹，再次启动会唤起相同数据目录下的已有窗口。

从源码构建需要稳定版 Rust 和对应的链接工具链。Windows 可使用 MSVC 工具链配合 Visual Studio 的「使用 C++ 的桌面开发」，或 GNU 工具链配合含 `gcc`、`windres` 和 `ar` 的 MinGW-w64。保留 `设计稿/声屿音乐-夜航版/assets` 目录。仓库不提交可执行文件。

```powershell
.\start.bat -Check
.\start.bat -BuildOnly
.\dist\shengyu.exe
```

`-Check` 检查已有程序或 Cargo 配置。已有构建时，更新源码后需要再运行 `-BuildOnly`。启动日志在 `dist\launcher.log`。开发时也可以运行 `cargo run --locked`。

编译安装包需要 NSIS 3、Modern UI 2 和简体中文语言包。在 x64 Windows 上运行以下命令，生成的安装包位于 `dist`。也可以用 `-MakeNsis` 指定 `makensis.exe` 的路径。

```powershell
powershell.exe -NoProfile -File .\scripts\build-installer.ps1
```

## 开始听歌

- 在「音乐库」里添加音乐、导入文件夹，或把文件拖进窗口。支持 MP3、FLAC、WAV、AIFF、Vorbis、AAC 和 M4A 等常见音频。实际支持取决于容器与编码。部分 Opus、WebM、WMA、WavPack、APE 文件需要额外安装 FFmpeg。
- 按 `Ctrl+K` 查询歌曲、歌手、专辑、歌单、歌词和电台。回车搜索本机曲库与已加载的目录，按 `Ctrl+Enter` 或点击「搜网易云」发起在线查询。按 `Esc` 或点击遮罩收起弹窗，最近搜索旁的 × 只删除对应记录。选择「排行榜」可以查看本地与在线榜单，在线曲目支持单首或整榜加入音乐库。加入音乐库只保存曲目信息。
- 在「发现音乐」打开「抖音热歌 · 中文精选」，可查看 16 首歌曲的资料、时长和概念封面。选曲参考 2026 年 12 月的[抖音热歌榜](https://xingyuan.beer/board/douyin/douyin-music-hot)和[QQ 音乐抖音热歌榜](https://xingyuan.beer/board/qq/qq-douyin?src=seo)。这是固定选辑，浏览时无需联网。
- 点击左下角唱片或按 `N` 进入沉浸播放页。可切换唱片与封面，右侧可看歌词、接下来播放、相似推荐和歌曲信息。普通播放页只允许从顶部中央空白区拖动窗口，双击该处可最大化或还原。点左上角的向下箭头返回。
- 进度条横跨底部控制栏上沿。悬停预览目标时间和总时长，点击跳转，或拖动后松手完成定位。切歌或打开弹窗会取消未完成的拖动。直播不支持定位。
- 在歌词区用滚轮、触控板或按住鼠标左键上下拖动，浏览时播放进度照常前进。悬停可查看时间，单击某句跳到对应位置。暂停时选句会保持暂停。点击「回到当前」，或移出歌词区约 5 秒，恢复自动跟随。
- 点顶栏的太阳或月亮切换主题。明亮主题使用晨海背景，深色主题保留夜景。播放页、全屏、底部控制栏、弹窗和桌面歌词都会跟随主题。歌词颜色会根据背景调整显示亮度，保留你的原始选择。
- 点右上角全屏图标或按 `F11` 铺满当前显示器。静置或切到其他窗口约 3 秒后，底栏和左上角的退出按钮会一起淡出，唱片和歌词保持原位。在窗口内移动鼠标即可唤出控件。点双斜箭头或按 `Esc` 退出全屏，有弹窗时 `Esc` 先关弹窗。
- 点「词」可调校歌词和手动选版本，点频谱进入音乐可视化。歌曲菜单还可以制作海报和管理歌单。
- 队列支持下一首播放、拖拽排序和清空。「设置」可调整五段均衡器、四种音效、交叉淡变、睡眠定时、私密收听、桌面歌词和歌词颜色。
- Windows 版支持托盘、系统媒体控制、任务栏进度和缩略图按钮。缩略图里的「上一首」「播放 / 暂停」「下一首」图标跟随 Windows 系统主题切换颜色。播放器提供置顶迷你窗和独立桌面歌词。其他系统的桌面集成未经本轮验证。

| 按键 | 操作 |
| --- | --- |
| 空格、左右方向键 | 播放或暂停、上一首或下一首 |
| 上下方向键、M | 调节音量、静音 |
| L、Q、E | 喜欢、播放队列、均衡器 |
| N、F11 | 切换沉浸播放页、切换全屏 |
| Esc | 依次关闭浮层、退出全屏或返回 |

## 音源、歌词和隐私

1. 首页华语精选提供曲目信息和概念封面。仓库保留原项目的六首合成试听，未附带精选歌曲的商业录音。播放器优先使用曲名、歌手和时长匹配的本地音频。
2. 在线搜索、榜单、封面和在线播放使用网易云音乐接口。播放前检查平台是否提供完整音源，跳过无权限和仅试听的录音。没有可用版本时可以重新检查或导入自己的文件。第三方接口、网络、曲目权限和地区都会影响结果。没有账号登录、付费解锁或音频下载功能。
3. 在线音频在内存中分段缓冲。临时播放地址最长缓存 8 分钟，不写入存档。点击播放一首失败时保留原来的播放和队列。「播放全部」会跳过不能播放的曲目。直播和合成试听不参与交叉淡变。
4. 歌词优先级依次为手动关联、同名 LRC、内置演示歌词、自动匹配缓存。无歌词时优先按曲目编号查询，否则用歌名和歌手查找，在本机校验版本与时长。自动匹配会向音乐服务发送相应的编号或关键词，不上传音频、文件路径或整份曲库。可在设置中关闭。
5. 手动选择或导入的同步歌词保存在本机。可在「词 → 手动匹配」确认录音版本，或直接导入本地 LRC。支持增强 LRC 的逐字时间、重复时间戳和偏移。每首歌可独立校准 ±10 秒。解除关联会保留源文件，并暂停该曲的自动匹配，直至主动重试。
6. 私密收听期间不新增最近播放、听歌统计和搜索历史，暂停自动匹配歌词。主动在线搜索、播放和手动搜词仍会联网。收藏、歌单、队列、播放位置和设置仍然保存在本机。
7. 央广直播和部分本地编码需要 FFmpeg。可把 `ffmpeg.exe` 和 `ffprobe.exe` 放到程序旁边，加入系统 PATH，或将 `FFMPEG_PATH` 设为 `ffmpeg.exe` 的绝对路径。普通 MP3、FLAC 和 WAV 可直接播放。

## 数据迁移

默认目录为 `%USERPROFILE%\.shengyu-music-rust`。首次启动发现 `%USERPROFILE%\.shengyu-music\state.json` 时，程序只读导入旧版支持的数据，并在新目录保存 `electron-state.original.json`。原文件和本地音频保留原位。自定义 Electron 目录不会被自动扫描。

后续保存使用 `state.json`，前一份有效存档保存在 `state.previous.json`。遇到损坏、未知版本或主文件缺失但备份仍在的存档时，程序会提示并暂停写入。移动硬盘断开时，失效曲目进入「暂不可用」筛选。重新连接后点「检查本地文件」即可恢复。

设置绝对路径 `SHENGYU_RUST_HOME` 可使用隔离数据目录。显式指定目录后会跳过 Electron 自动导入。请勿指向旧版目录。测试脚本使用独立的临时目录。

## 开发验证

Windows 优先的 Rust 原生音乐播放器。界面使用 eframe 和 egui，音频由 Symphonia 解码、rodio 输出，Lofty 读取标签和封面。主视觉、唱片、图标和默认封面在构建时嵌入程序。启动无需 Node.js、Electron 或 WebView。

```powershell
cargo fmt --all -- --check
cargo clippy --locked --all-targets --no-deps -- -D warnings
cargo test --locked
.\start.bat -BuildOnly
powershell.exe -NoProfile -File .\scripts\test-native.ps1 -AllScreens -SingleInstance
```

常规测试使用离线数据。真实声卡、FFmpeg 和联网元数据检查的运行方式见 [验收清单](docs/product/rust-migration.md)。原 Electron 的 `src`、npm 配置和历史文档保留用于迁移对照。Rust 的入口为 `native/main.rs`。


[功能与验收清单](docs/product/rust-migration.md) · [早期设计稿](设计稿/声屿音乐-夜航版/整体设计稿.png) · [离线交互稿](设计稿/声屿音乐-夜航版/gallery.html) · [Electron 历史说明](README.electron.md)
