# Windows 启动与用户数据

## 日常使用

在项目根目录双击 `start.bat`：显示构建进度和运行日志。双击 `start.vbs`：隐藏命令行窗口，失败时弹出提示。两者调用同一个 `scripts/start-project.ps1`，项目路径根据脚本自身位置确定，支持空格和中文路径。

启动流程：

1. 检查 Node.js、npm 和本地依赖；首次使用需要先执行 `npm install`。
2. 如果本项目已经运行，先提示通过托盘「退出」关闭应用，再重新启动。启动器不会强行结束进程，防止尚未落盘的数据丢失。
3. 执行 `npm run build`，完成主进程和界面的类型检查并重新构建当前源码。
4. 构建成功后执行 `npm run start -- --skipBuild`，运行刚生成的 `out/`。构建失败就停止，错误写入启动日志。
5. 主进程在获取单实例锁和打开窗口之前确定固定用户目录，再加载数据。

更新代码后，退出旧进程，再双击任一脚本即可。脚本读取的是这个项目目录里已经保存的源码，不会自动拉取远程 Git 提交。后台旧进程不会因重新构建而自动变成新版本。

启动日志位于 `%USERPROFILE%\.shengyu-music\logs\launcher.log`。安装版需要重新打包或安装新版才能更新程序；源码启动脚本不会更新已安装的可执行文件。

## 一个固定目录

Windows 默认统一使用：

```text
%USERPROFILE%\.shengyu-music\
  state.json                       当前唯一用户存档
  covers\                          本地音乐内嵌封面缓存
  state.before-path-migration.json  首次路径迁移前的原始 JSON 副本
  migration.json                   首次路径迁移的来源、时间和备份文件名
  logs\launcher.log                启动器日志
```

只有发生首次历史路径迁移时才会生成上述两个迁移文件。Chromium 也会在固定目录创建自己的缓存和会话文件，这些子目录不是新的用户账号。修改功能、重新构建、修改项目版本号和移动项目文件夹都不改变这个目录。

`src/main/user-data.ts` 负责路径选择与首次迁移；`src/main/index.ts` 在 `app.whenReady()` 和 `app.requestSingleInstanceLock()` 之前设置 `userData` 与 `sessionData`。因此开发启动、源码启动脚本和未来由这份代码构建的安装版使用同一个目录。macOS/Linux 保留 Electron 默认路径。

## Codex MSIX 为什么会出现两份数据

Electron 默认把 `userData` 放在 AppData 下，目录名由应用名决定；本项目开发包名为 `shengyu-music`，安装产品名为「声屿音乐」，默认路径可能随运行形态改变。

此外，启用了文件虚拟化的 MSIX 应用可能把 AppData 写入包的私有位置，进程仍看到逻辑上的普通 AppData 路径。Codex 中启动的子进程也需要考虑这种环境。常见的物理目录是：

```text
%LOCALAPPDATA%\Packages\OpenAI.Codex_<包标识>\LocalCache\Roaming\shengyu-music
```

所以仅把 `%APPDATA%` 设置为某个值不能保证两种启动环境访问同一物理存档。本项目把固定目录放在用户主目录的 `.shengyu-music` 下，避开 AppData 映射，并在首次迁移时显式检查历史映射位置。Microsoft 的行为说明见 [Understanding how packaged desktop apps run on Windows](https://learn.microsoft.com/en-us/windows/msix/desktop/desktop-to-uwp-behind-the-scenes)。Electron 的路径设置见 [app.getPath / app.setPath](https://www.electronjs.org/docs/latest/api/app)。

## 首次迁移与后续加载

固定目录还没有 `state.json` 时，程序查找：

- Electron 原本的默认用户目录。
- 普通 AppData Roaming 下的 `shengyu-music` 和「声屿音乐」。
- `OpenAI.Codex_*` 包目录及 `CODEX_WINDOWS_SANDBOX_PACKAGE_FAMILY` 指明的包目录中，对应的 `LocalCache\Roaming`、`LocalCache\Local` 和 `RoamingState` 历史路径。

程序按照 **`state.json` 文件的最后修改时间** 选择最新的有效存档；目录的时间、Cache 的时间和应用版本号不作为依据。损坏的候选会记录警告；如果找到存档但所有候选都不可读，则停止启动，保留原始文件。

程序先保存原始 JSON 副本，再复制 `covers`，修复本地曲目封面地址中的旧路径，最后原子提交 `state.json` 并记录来源。不会搬走或删除旧目录，也不复制 Chromium 的缓存、锁和会话数据库。音乐文件本体仍留在原来的磁盘位置。

固定目录已经有存档后，每次启动只加载它；即使旧目录的时间后来更新，也不会覆盖固定存档。这里的「最新用户数据」指上一次正常使用并保存到固定目录的数据。两份历史存档不会自动合并；如果过去分别用过两份账号，首次迁移选择其中时间最新的一份，另一份原档仍保留。

如果迁移记录存在但当前存档被删掉，或当前存档无法读取，程序会提示错误并停止。应先退出应用、保留现有文件，再从明确的备份恢复，不能默默创建空存档覆盖问题。

## 后续新增功能时的约定

一般新增字段由 `state-store.ts` 的 `migrate()` / `migrateSettings()` 在加载同一份 JSON 时补默认值；不需要重新搬目录，也不需要每次由 Codex 手工复制数据。

如果未来改动字段含义、数据结构或存储方式，开发者必须实现相应的版本迁移与备份逻辑，并验证旧存档可以升级。启动器只负责运行最新版代码，不会自动推断新旧数据结构之间的转换规则。禁止为了验收新功能而更改正式用户目录。

需要独立的测试账号时，可以临时指定绝对路径：

```powershell
$env:SHENGYU_USER_DATA_DIR = 'D:\temp\shengyu-test-profile'
.\start.bat
```

显式指定目录会跳过正式历史数据的自动导入，以免测试读取或修改真实用户存档。移除该环境变量后重新启动就回到默认固定目录；不要在普通快捷方式中永久设置临时测试路径。

## 验证

```powershell
node --test scripts/test-user-data.cjs
powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/start-project.ps1 -Check
powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/start-project.ps1 -BuildOnly
```

回归测试在临时目录中验证普通路径、MSIX 映射路径、最新有效存档选择、只迁移一次、原档备份、封面地址修复与错误保护，不会修改真实用户数据。
