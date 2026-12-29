# Build the Rust binary and an interactive, per-user x64 NSIS installer.
[CmdletBinding()]
param([string]$MakeNsis, [switch]$SkipBuild)

$ErrorActionPreference = 'Stop'
# Render the wizard's record motif at double resolution without bundling a
# separate installer graphics dependency or committing generated bitmaps.
function New-WizardArtwork([string]$Path) {
    Add-Type -AssemblyName System.Drawing
    $bitmap = [Drawing.Bitmap]::new(328, 628, [Drawing.Imaging.PixelFormat]::Format24bppRgb)
    $canvas = [Drawing.Graphics]::FromImage($bitmap)
    $sky = [Drawing.Drawing2D.LinearGradientBrush]::new(
        [Drawing.Rectangle]::new(0, 0, 328, 628), [Drawing.Color]::FromArgb(9,23,33),
        [Drawing.Color]::FromArgb(44,55,68), 65.0)
    $disc = [Drawing.Drawing2D.LinearGradientBrush]::new(
        [Drawing.Rectangle]::new(-66, 92, 460, 460), [Drawing.Color]::FromArgb(53,64,77),
        [Drawing.Color]::FromArgb(4,7,12), 52.0)
    $label = [Drawing.Drawing2D.LinearGradientBrush]::new(
        [Drawing.Rectangle]::new(66, 224, 196, 196), [Drawing.Color]::FromArgb(255,93,56),
        [Drawing.Color]::FromArgb(251,172,93), 75.0)
    $groove = [Drawing.Pen]::new([Drawing.Color]::FromArgb(27,222,232,247), 1.4)
    $shine = [Drawing.Pen]::new([Drawing.Color]::FromArgb(125,244,237,221), 1.8)
    try {
        $canvas.SmoothingMode = [Drawing.Drawing2D.SmoothingMode]::AntiAlias
        $canvas.FillRectangle($sky, 0, 0, 328, 628)
        $canvas.FillEllipse($disc, -66, 92, 460, 460)
        foreach ($r in 110..228) {
            if ($r % 6 -eq 0) { $canvas.DrawEllipse($groove, 164-$r, 322-$r, 2*$r, 2*$r) }
        }
        $canvas.DrawEllipse($shine, -65, 93, 458, 458)
        $canvas.FillEllipse($label, 66, 224, 196, 196)
        $canvas.DrawEllipse($shine, 73, 231, 182, 182)
        $wave = @(8,14,26,17,38,53,23,35,16,40,23,13,8)
        for ($i = 0; $i -lt $wave.Count; $i++) {
            $h = $wave[$i]
            $canvas.FillRectangle([Drawing.Brushes]::White, 101 + 10*$i, 322-$h, 6, 2*$h)
        }
        $canvas.DrawLine($shine, 140, 580, 188, 580)
        $bitmap.Save($Path, [Drawing.Imaging.ImageFormat]::Bmp)
    } finally {
        foreach ($part in @($shine, $groove, $label, $disc, $sky, $canvas, $bitmap)) { $part.Dispose() }
    }
}

$root = Split-Path -Parent $PSScriptRoot
$dist = Join-Path $root 'dist'
$previous = Get-Location
try {
    Set-Location -LiteralPath $root
    if (!$MakeNsis) {
        $candidates = @(
            (Get-Command makensis.exe -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1 -ExpandProperty Source)
            (Join-Path ([Environment]::GetFolderPath('ProgramFilesX86')) 'NSIS\makensis.exe')
            (Join-Path $env:ProgramFiles 'NSIS\makensis.exe')
        )
        # Existing Electron development machines may already have a portable NSIS.
        $cache = Join-Path $env:LOCALAPPDATA 'electron-builder\Cache\nsis'
        if (Test-Path -LiteralPath $cache -PathType Container) {
            $candidates += Get-ChildItem -LiteralPath $cache -Directory -Filter 'nsis-3.*' |
                Sort-Object -Descending -Property Name |
                ForEach-Object { Join-Path $_.FullName 'makensis.exe' }
        }
        $MakeNsis = $candidates | Where-Object { $_ -and (Test-Path -LiteralPath $_ -PathType Leaf) } | Select-Object -First 1
    }
    if (!$MakeNsis) { throw 'Install NSIS 3 with Modern UI 2 and Simplified Chinese or pass -MakeNsis <path>.' }
    $compiler = (Resolve-Path -LiteralPath $MakeNsis).Path
    $metadata = & cargo.exe metadata --locked --no-deps --format-version 1 | ConvertFrom-Json
    if ($LASTEXITCODE) { throw 'Cargo metadata failed.' }
    $version = ($metadata.packages | Where-Object { $_.name -eq 'shengyu' }).version
    if ($version -notmatch '^\d+\.\d+\.\d+$') { throw 'Expected a numeric three-part version.' }
    if (!$SkipBuild) {
        & cargo.exe build --locked --release
        if ($LASTEXITCODE) { throw 'Release build failed.' }
    }
    $binary = Join-Path $metadata.target_directory 'release\shengyu.exe'
    if (!(Test-Path -LiteralPath $binary -PathType Leaf)) { throw "Missing release binary: $binary" }
    if ((Get-Item -LiteralPath $binary).VersionInfo.ProductVersion -ne $version) {
        throw 'Executable version differs from Cargo.toml. Rebuild before packaging.'
    }
    $file = [IO.BinaryReader]::new([IO.File]::OpenRead($binary))
    try {
        $file.BaseStream.Position = 0x3c
        $file.BaseStream.Position = $file.ReadInt32()
        if ($file.ReadUInt32() -ne 0x4550 -or $file.ReadUInt16() -ne 0x8664) {
            throw 'Build the Windows x86-64 target before packaging.'
        }
    } finally { $file.Dispose() }
    $size = [Math]::Ceiling((Get-Item -LiteralPath $binary).Length / 1KB) + 256
    $null = [IO.Directory]::CreateDirectory($dist)
    $installer = Join-Path $dist "ShengyuMusic-Setup-$version-x64.exe"
    $script = Join-Path $PSScriptRoot 'windows-installer.nsi'
    $artwork = Join-Path $metadata.target_directory 'wizard-vinyl.bmp'
    New-WizardArtwork $artwork
    & $compiler /V3 /WX "/DWIZARD_ART=$artwork" "/DAPP_VERSION=$version" "/DAPP_FILE=$binary" "/DOUTPUT_FILE=$installer" "/DSIZE_KB=$size" $script
    if ($LASTEXITCODE -or !(Test-Path -LiteralPath $installer -PathType Leaf)) { throw 'NSIS build failed.' }
    Write-Host "Installer ready: $installer"
} finally {
    Set-Location -LiteralPath $previous.Path
}
