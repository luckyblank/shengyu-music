[CmdletBinding()]
param(
    [switch]$Check,
    [switch]$BuildOnly,
    [switch]$Quiet
)

$ErrorActionPreference = 'Stop'
$projectRoot = [IO.Path]::GetFullPath((Split-Path -Parent $PSScriptRoot))
$logPath = $null
$launcherMutex = $null
$ownsMutex = $false
$previousDirectory = Get-Location

function Write-LauncherLog {
    param([string]$Message)
    $line = '[{0}] {1}' -f (Get-Date -Format 'yyyy-MM-dd HH:mm:ss'), $Message
    if ($script:logPath) {
        Add-Content -LiteralPath $script:logPath -Value $line -Encoding UTF8 -ErrorAction Stop
    }
    if (-not $Quiet) { Write-Host $line }
}

function Invoke-ProjectNpm {
    param([string[]]$NpmArguments)
    Write-LauncherLog ('npm ' + ($NpmArguments -join ' '))
    # Windows PowerShell 5 会把原生 stderr 包装为错误记录；警告不能中断构建。
    $previousPreference = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        & $script:npmPath @NpmArguments 2>&1 | ForEach-Object {
            $line = $_.ToString()
            Add-Content -LiteralPath $script:logPath -Value $line -Encoding UTF8 -ErrorAction Stop
            if (-not $Quiet) { Write-Host $line }
        }
        $commandExitCode = $LASTEXITCODE
    }
    finally {
        $ErrorActionPreference = $previousPreference
    }
    if ($commandExitCode -ne 0) {
        throw ('npm {0} 失败（退出码 {1}）。已停止，不会回退启动旧构建。' -f ($NpmArguments -join ' '), $commandExitCode)
    }
}

try {
    if ($Check -and $BuildOnly) { throw '-Check 与 -BuildOnly 不能同时使用。' }
    $profilePath = $env:SHENGYU_USER_DATA_DIR
    $hasExplicitProfile = -not [string]::IsNullOrWhiteSpace($profilePath)
    if (-not $hasExplicitProfile) {
        $userProfilePath = $env:USERPROFILE
        if ([string]::IsNullOrWhiteSpace($userProfilePath)) {
            $userProfilePath = [Environment]::GetFolderPath('UserProfile')
        }
        $profilePath = Join-Path $userProfilePath '.shengyu-music'
    }
    # 不依赖 APPDATA：Codex MSIX 的同名路径可能映射到 LocalCache\Roaming。
    if ($profilePath -notmatch '^(?:[A-Za-z]:[\\/]|\\\\[^\\/]+[\\/][^\\/]+(?:[\\/]|$))') {
        throw 'SHENGYU_USER_DATA_DIR 必须是绝对路径，例如 D:\ShengyuData。'
    }
    $profilePath = [IO.Path]::GetFullPath($profilePath)
    if ($hasExplicitProfile) {
        $env:SHENGYU_USER_DATA_DIR = $profilePath
    }
    else {
        # 默认入口不能伪装为显式隔离配置，否则应用不会执行历史数据首次迁移。
        Remove-Item Env:SHENGYU_USER_DATA_DIR -ErrorAction SilentlyContinue
    }
    $logDirectory = Join-Path $profilePath 'logs'
    New-Item -ItemType Directory -Path $logDirectory -Force | Out-Null
    $logPath = Join-Path $logDirectory 'launcher.log'

    # 防止多次双击同时重写同一个 out/；只锁定本项目，不影响其他 Electron 应用。
    $hasher = [Security.Cryptography.SHA256]::Create()
    try {
        $projectHash = [BitConverter]::ToString($hasher.ComputeHash([Text.Encoding]::UTF8.GetBytes($projectRoot.ToLowerInvariant()))).Replace('-', '').Substring(0, 24)
    }
    finally { $hasher.Dispose() }
    $launcherMutex = New-Object Threading.Mutex($false, ('Local\ShengyuMusic.Launcher.' + $projectHash))
    try { $ownsMutex = $launcherMutex.WaitOne(0) }
    catch [Threading.AbandonedMutexException] { $ownsMutex = $true }
    if (-not $ownsMutex) { throw '此项目的启动器已经运行。请通过托盘退出旧窗口，等待启动器结束后再启动。' }

    if (Test-Path -LiteralPath $logPath -PathType Leaf) {
        Copy-Item -LiteralPath $logPath -Destination (Join-Path $logDirectory 'launcher.previous.log') -Force
    }
    Set-Content -LiteralPath $logPath -Value 'Shengyu Music launcher' -Encoding UTF8
    Write-LauncherLog ('项目目录：' + $projectRoot)
    Write-LauncherLog ('固定用户数据目录：' + $profilePath)
    Write-LauncherLog '每次正常启动均先执行类型检查并重新构建；构建失败立即停止。'
    Set-Location -LiteralPath $projectRoot

    $nodeCommand = Get-Command node.exe -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
    $npmCommand = Get-Command npm.cmd -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
    if (-not $nodeCommand -or -not $npmCommand) { throw '未找到 node.exe 或 npm.cmd。请先安装 Node.js，并重新打开启动器。' }
    $script:npmPath = $npmCommand.Source
    if (-not (Test-Path -LiteralPath (Join-Path $projectRoot 'node_modules') -PathType Container)) {
        throw '缺少 node_modules。请先在项目目录手动执行 npm install。'
    }
    $electronPath = Join-Path $projectRoot 'node_modules\electron\dist\electron.exe'
    if (-not (Test-Path -LiteralPath $electronPath -PathType Leaf)) {
        throw '缺少本项目的 Electron。请检查依赖安装；启动器不会自动下载安装。'
    }
    # Electron-vite 的入口参数是点号；也兼容显式传入项目绝对路径。
    $entryPattern = '(?i)(?:^|\s)(?:"\."|\.|"' + [regex]::Escape($projectRoot) + '"|' + [regex]::Escape($projectRoot) + ')(?:\s|$)'
    $running = @(Get-CimInstance -ClassName Win32_Process -Filter "Name = 'electron.exe'" -ErrorAction Stop | Where-Object {
        $_.ExecutablePath -and
        [string]::Equals($_.ExecutablePath, $electronPath, [StringComparison]::OrdinalIgnoreCase) -and
        $_.CommandLine -and $_.CommandLine -notmatch '(?i)(?:^|\s)--type=' -and $_.CommandLine -match $entryPattern
    })
    if ($running.Count -gt 0) {
        throw ('本项目仍在运行（PID {0}）。请通过托盘退出旧窗口，再启动以加载最新功能；启动器不会强制结束进程。' -f (($running | ForEach-Object ProcessId) -join ', '))
    }
    # Codex 会携带该变量；保留它会让 Electron 只作为 Node 运行而不显示窗口。
    Remove-Item Env:ELECTRON_RUN_AS_NODE -ErrorAction SilentlyContinue
    $env:ELECTRON_ENTRY = '.'
    Write-LauncherLog ('Node：' + $nodeCommand.Source)
    Write-LauncherLog ('npm：' + $npmPath)
    if ($Check) {
        Write-LauncherLog '环境检查通过；未构建、未启动播放器。'
    }
    else {
        Invoke-ProjectNpm -NpmArguments @('run', 'build')
        if ($BuildOnly) {
            Write-LauncherLog '最新源码构建完成；按 -BuildOnly 要求未启动播放器。'
        }
        else {
            Write-LauncherLog '构建成功，启动本次构建；用户数据兼容与首次迁移由应用处理。'
            Invoke-ProjectNpm -NpmArguments @('run', 'start', '--', '--skipBuild')
            Write-LauncherLog '播放器已退出。'
        }
    }
    $exitCode = 0
}
catch {
    $message = '[ERROR] ' + $_.Exception.Message
    if ($logPath) {
        try { Add-Content -LiteralPath $logPath -Value $message -Encoding UTF8 -ErrorAction Stop } catch { }
    }
    if (-not $Quiet) {
        Write-Host $message -ForegroundColor Red
        if ($logPath) { Write-Host ('日志：' + $logPath) }
    }
    $exitCode = 1
}
finally {
    Set-Location -LiteralPath $previousDirectory.Path
    if ($ownsMutex) { $launcherMutex.ReleaseMutex() }
    if ($launcherMutex) { $launcherMutex.Dispose() }
}
exit $exitCode
