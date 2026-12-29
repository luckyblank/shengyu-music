# Tests the actual package under the current user. Never touch an existing install.
[CmdletBinding()]
param(
    [string]$Installer,
    [string]$Executable,
    [string]$OutputDirectory = [IO.Path]::GetTempPath()
)

$ErrorActionPreference = 'Stop'
$dist = Join-Path (Split-Path -Parent $PSScriptRoot) 'dist'
if (!$Executable) { $Executable = Join-Path $dist 'shengyu.exe' }
$binary = Get-Item -LiteralPath $Executable
$version = $binary.VersionInfo.ProductVersion
if (!$version) { throw 'Expected a release executable with version resources.' }
if (!$Installer) { $Installer = Join-Path $dist "ShengyuMusic-Setup-$version-x64.exe" }
$setup = Get-Item -LiteralPath $Installer
if ($setup.VersionInfo.ProductVersion -ne $version) { throw 'Unexpected installer version.' }
if (![Environment]::Is64BitProcess) { throw 'Run with 64-bit PowerShell.' }
$key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\ShengyuMusicRust'
if (Test-Path -LiteralPath $key) { throw 'An installation already exists. Use a clean Windows account for this test.' }

$run = Join-Path $OutputDirectory ('shengyu-setup-' + [Guid]::NewGuid().ToString('N'))
$run = [IO.Directory]::CreateDirectory($run).FullName
$folder = -join ([char[]]@(0x58f0,0x5c7f,0x97f3,0x4e50))
if ($binary.VersionInfo.ProductName -cne $folder -or $binary.VersionInfo.FileDescription -cne $folder -or
    $setup.VersionInfo.ProductName -cne $folder) { throw 'Unexpected Windows product name.' }
$dest = Join-Path $run "$folder $version"
$other = Join-Path $run 'portable'
$installed = Join-Path $dest 'shengyu.exe'
$uninstaller = Join-Path $dest 'Uninstall-Shengyu.exe'
$sentinel = Join-Path $dest 'keep.txt'
$oldHome = $env:SHENGYU_RUST_HOME
$oldScreen = $env:SHENGYU_SCREEN
$oldCapture = $env:SHENGYU_CAPTURE

function Invoke-Package([string]$Path, [string]$Arguments, [int]$ExpectedExitCode = 0) {
    $options = @{ FilePath = $Path; PassThru = $true; WindowStyle = 'Hidden' }
    if ($Arguments) { $options.ArgumentList = $Arguments }
    $process = Start-Process @options
    $null = $process.Handle
    try {
        if (!$process.WaitForExit(90000)) { throw "Timeout running $Path" }
        if ($process.ExitCode -ne $ExpectedExitCode) {
            throw "Unexpected exit $($process.ExitCode) running $Path, expected $ExpectedExitCode"
        }
    } finally { $process.Dispose() }
}

function Test-Registration {
    if (!(Test-Path -LiteralPath $key)) { return $false }
    return (Get-ItemProperty -LiteralPath $key).InstallLocation -eq $dest
}

function Confirm-Install {
    if (!(Test-Registration)) { throw 'Wrong install location.' }
    $reg = Get-ItemProperty -LiteralPath $key
    if ($reg.DisplayName -cne $folder -or $reg.DisplayVersion -ne $version -or $reg.UninstallString -ne ('"' + $uninstaller + '"') -or
        !(Test-Path -LiteralPath $uninstaller -PathType Leaf) -or !(Test-Path -LiteralPath $reg.DisplayIcon -PathType Leaf)) {
        throw 'Missing or incorrect Windows uninstall metadata.'
    }
    if ($reg.StartLink -or $reg.DesktopLink) { throw 'Unexpected shortcut registration.' }
    if ((Get-FileHash -LiteralPath $binary.FullName).Hash -ne (Get-FileHash -LiteralPath $installed).Hash) {
        throw 'The installed binary differs from the tested build.'
    }
}

function Remove-TestInstallation {
    if (!(Test-Registration) -or !(Test-Path -LiteralPath $uninstaller -PathType Leaf)) { return }
    Invoke-Package $uninstaller '/S'
    # NSIS may relaunch the uninstaller from a temporary directory.
    for ($n = 0; $n -lt 300; $n++) {
        if (!(Test-Path -LiteralPath $key) -and !(Test-Path -LiteralPath $uninstaller)) { return }
        Start-Sleep -Milliseconds 100
    }
    throw "Test uninstaller did not finish in $dest"
}

try {
    Write-Host "Isolated installer test in $run"
    $env:SHENGYU_RUST_HOME = Join-Path $run 'profile'
    $env:SHENGYU_SCREEN = 'now'
    $env:SHENGYU_CAPTURE = Join-Path $run 'installed.png'
    $state = Join-Path $env:SHENGYU_RUST_HOME 'state.json'
    $null = [IO.Directory]::CreateDirectory($other)
    $portable = Join-Path $other 'shengyu.exe'
    [IO.File]::WriteAllText($portable, 'existing copy')
    # NSIS requires the absolute unquoted /D argument last, including spaces.
    Invoke-Package $setup.FullName "/S /NoShortcuts /D=$other" -ExpectedExitCode 4
    if ([IO.File]::ReadAllText($portable) -ne 'existing copy' -or (Test-Path -LiteralPath $key)) {
        throw 'Installer overwrote a portable copy.'
    }
    Write-Host 'PASS protected an existing portable executable'

    Invoke-Package $setup.FullName "/S /NoShortcuts /D=$dest"
    Confirm-Install
    Write-Host "PASS custom install with Unicode and spaces, version $version, exact binary, no shortcuts"
    [IO.File]::WriteAllText($sentinel, 'keep me')
    Invoke-Package $installed
    if (!(Test-Path -LiteralPath $env:SHENGYU_CAPTURE) -or !(Test-Path -LiteralPath $state)) {
        throw 'Installed app did not start with an isolated profile.'
    }
    Write-Host 'PASS installed app launched and rendered a frame'
    $hash = (Get-FileHash -LiteralPath $state).Hash
    # Hold a read lock to simulate a player that has not exited yet.
    $lock = [IO.File]::Open($installed, 'Open', 'Read', 'Read')
    try {
        Invoke-Package $setup.FullName '/S /NoShortcuts' -ExpectedExitCode 3
    } finally { $lock.Dispose() }
    Confirm-Install
    Write-Host 'PASS refused to overwrite a busy player'
    Invoke-Package $setup.FullName '/S /NoShortcuts'
    Confirm-Install
    Write-Host 'PASS reinstallation retained the custom path'
    Remove-TestInstallation
    if ((Test-Path -LiteralPath $installed) -or (Test-Path -LiteralPath (Join-Path $dest 'shengyu.ico')) -or
        (Test-Path -LiteralPath $key) -or [IO.File]::ReadAllText($sentinel) -ne 'keep me' -or
        (Get-FileHash -LiteralPath $state).Hash -ne $hash) {
        throw 'Uninstall left app files or modified unrelated data.'
    }
    Write-Host 'PASS uninstall removed app files and registration, retained profile and unrelated file'
} finally {
    $env:SHENGYU_RUST_HOME = $oldHome
    $env:SHENGYU_SCREEN = $oldScreen
    $env:SHENGYU_CAPTURE = $oldCapture
    Remove-TestInstallation
}
