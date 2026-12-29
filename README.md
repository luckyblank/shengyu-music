# 声屿音乐 · 夜航

`feat/rust-desktop` 是 Windows 优先的原生桌面版。界面由 Rust 的 eframe 和 egui 绘制，音频使用 rodio 和 Symphonia，曲库用 Lofty 读取标签。构建和启动无需 Node.js、Electron 或 WebView。

[查看夜航版交互设计稿](设计稿/声屿音乐-夜航版/gallery.html) · [16 屏总览](设计稿/声屿音乐-夜航版/整体设计稿.png) · [Electron 历史说明](README.electron.md)

## 快速开始

- 本机已有构建时，直接打开 `dist\shengyu.exe`，或双击 `start.vbs`。需要看启动提示时使用 `start.bat`。
- 首次从源码构建需要稳定版 Rust 与相应的 C++ 链接工具链。Windows 用户可选 Rust MSVC 工具链和 Visual Studio 的「使用 C++ 的桌面开发」。也可用 GNU 工具链及配套 MinGW-w64 binutils。
- 在项目目录运行 `start.bat -Check` 检查已有程序或 Cargo 配置。`start.bat -BuildOnly` 重新编译并复制到 `dist`。更新源码后需重新构建。启动错误可查看 `dist\launcher.log`。
- 直接使用 Cargo 的开发者可运行以下命令。程序使用系统中文字体，Windows 默认首选微软雅黑。

```powershell
cargo fmt --all -- --check
cargo test --locked
cargo run --locked
cargo build --locked --release
```

从源码构建时，保留 `设计稿/声屿音乐-夜航版/assets`，应用编译时将主视觉、图标与封面嵌入可执行文件。发行文件不进 Git。

## 第一次使用

1. 点击底部播放键即可试听项目自带的合成音源。点击左下角的唱片进入沉浸播放页。按空格暂停，左右键换歌，上下键调整音量。
2. 进入「本地音乐」添加文件或文件夹，也可直接拖入窗口，或用命令行传入路径。推荐 MP3、FLAC、WAV、Vorbis Ogg 与 AAC M4A。容器内的实际编码决定是否能解码。
3. 试听曲沿用旧版内置的演示歌词。同目录、同名的 LRC 歌词会自动识别。也能在播放时单独拖入 LRC。支持逐行同步、桌面歌词和歌词海报。
4. 点击爱心收藏，打开歌曲菜单创建或加入歌单。在队列里拖动手柄或使用上下按钮调整顺序。设置页提供 5 段均衡器、交叉淡变、睡眠定时和私密收听。
5. 点击搜索栏或按 Ctrl+K 搜索本机曲库、歌单和精选目录。按 Q 查看队列，E 打开均衡器，N 进入播放页，Esc 返回，F11 切换全屏。

## 曲目来源与网络

- 首页和精选歌单提供华语曲目的目录信息与概念封面。程序未附带这些歌曲的录音或歌词。导入本地音频后，按曲名和歌手匹配，匹配成功后才会显示本地音源。内置 6 首试听使用项目原有的合成配方。
- 只有主动搜索在线目录或获取榜单时，才向网易云音乐目录发送相应关键词或榜单编号。第三方接口变化或网络故障时仍可使用本地曲库。当前版本不提供在线歌曲音频下载、在线歌词自动获取或账号同步。
- 央广电台需要联网及可用的 FFmpeg。可以设置 `FFMPEG_PATH` 为可执行文件的绝对路径，或将 `ffmpeg.exe` 放到应用旁边，或使用系统 PATH。普通本地播放无需 FFmpeg。
- Windows 下提供托盘、媒体控制、任务栏进度和迷你窗。其他操作系统的桌面集成尚未验证。

## 数据与迁移

默认写入 `%USERPROFILE%\.shengyu-music-rust`。首次运行时，如果发现旧版默认目录 `%USERPROFILE%\.shengyu-music\state.json`，会只读导入支持的数据，包括本地文件引用、歌单、收藏、播放记录和部分设置。源文件保留原位，原始存档快照写入新目录的 `electron-state.original.json`。后续保存保留上一次的 `state.previous.json`。

读取到损坏、未知版本或缺失主文件但仍有备份的存档时，会提示并暂停写入。此前自定义的 Electron 数据目录不会自动迁移。为 Rust 设置单独的绝对路径 `SHENGYU_RUST_HOME` 可用于隔离运行，设置后会跳过旧版自动导入。请勿指向旧版目录。私密收听会暂停新增播放记录、听歌统计和搜索历史，播放位置与设置仍保存在本机。

## 代码入口

| 文件 | 内容 |
| --- | --- |
| `native/main.rs`、`native/desktop.rs` | 原生窗口、键盘、托盘和系统媒体控制 |
| `native/art.rs`、`native/views.rs`、`native/panels.rs`、`native/preferences.rs` | 视觉资源、页面与交互 |
| `native/audio.rs`、`native/broadcast.rs`、`native/effects.rs` | 音频、直播解码、频谱和歌词 |
| `native/model.rs`、`native/library.rs`、`native/stats.rs`、`native/online.rs` | 播放状态、迁移、统计和在线目录 |
| `native/ui_tests.rs` | 离线模拟点击和页面渲染测试 |

Electron 的完整版本保存在 `main`。本分支保留了旧版 `src`、npm 配置与历史文档供迁移对照。Rust 入口在 `Cargo.toml` 中，运行时只加载原生程序。旧版启动说明适用于 `main`。
