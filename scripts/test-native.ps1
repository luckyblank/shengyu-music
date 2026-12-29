# Run after start.bat -BuildOnly. Only synthetic silence is used.
[CmdletBinding()]
param(
    [string]$Executable,
    [switch]$AllScreens,
    [switch]$SingleInstance,
    [string]$OutputDirectory = [IO.Path]::GetTempPath()
)

$ErrorActionPreference = 'Stop'
if (!$Executable) {
    $Executable = Join-Path (Split-Path -Parent $PSScriptRoot) 'dist\shengyu.exe'
}
$app = (Resolve-Path -LiteralPath $Executable).Path
$previousHome = $env:SHENGYU_RUST_HOME
$previousScreen = $env:SHENGYU_SCREEN
$previousCapture = $env:SHENGYU_CAPTURE
$run = Join-Path $OutputDirectory ('shengyu-smoke-' + [Guid]::NewGuid().ToString('N'))
$run = [IO.Directory]::CreateDirectory($run).FullName
$profileRoot = Join-Path $run 'profile'
$fixtureName = -join ([char[]]@(0x9759,0x97f3,0x6d4b,0x8bd5))
$fixture = Join-Path $run ($fixtureName + '.wav')
$sidecar = Join-Path $run ($fixtureName + '.LRC')

function New-SilentFixture {
    # Two seconds of mono 8 kHz signed 16-bit PCM.
    $writer = [IO.BinaryWriter]::new([IO.File]::Create($fixture))
    try {
        $writer.Write([Text.Encoding]::ASCII.GetBytes('RIFF'))
        $writer.Write([int]32036)
        $writer.Write([Text.Encoding]::ASCII.GetBytes('WAVEfmt '))
        $writer.Write([int]16)
        $writer.Write([int16]1)
        $writer.Write([int16]1)
        $writer.Write([int]8000)
        $writer.Write([int]16000)
        $writer.Write([int16]2)
        $writer.Write([int16]16)
        $writer.Write([Text.Encoding]::ASCII.GetBytes('data'))
        $writer.Write([int]32000)
        $writer.Write([byte[]]::new(32000))
    } finally {
        $writer.Dispose()
    }
    [IO.File]::WriteAllText($sidecar, '[00:00.00]<00:00.00>Test <00:01.00>cue', [Text.Encoding]::UTF8)
}

function Test-FixtureSaved([string]$Directory) {
    $stateFile = Join-Path $Directory 'state.json'
    if (!(Test-Path -LiteralPath $stateFile)) { return $false }
    $state = Get-Content -LiteralPath $stateFile -Encoding UTF8 -Raw | ConvertFrom-Json
    $local = @($state.state.tracks | Where-Object { $_.path })
    return ($state.format -eq 'shengyu-rust' -and $local.Count -eq 1 -and
        $local[0].title -eq $fixtureName -and $local[0].duration -eq 2 -and
        [IO.Path]::GetFileName($local[0].lyrics) -eq [IO.Path]::GetFileName($sidecar))
}

function Close-SmokeProcess($Process) {
    if ($Process) {
        if (!$Process.HasExited) {
            $Process.Kill()
            [void]$Process.WaitForExit(5000)
        }
        $Process.Dispose()
    }
}

function Invoke-ShengyuScreen([string]$Screen, [switch]$ImportAudio) {
    $env:SHENGYU_SCREEN = $Screen
    $env:SHENGYU_CAPTURE = Join-Path $run ($Screen + '.png')
    $options = @{
        FilePath = $app
        PassThru = $true
        WindowStyle = 'Hidden'
        RedirectStandardError = (Join-Path $run ($Screen + '.log'))
    }
    if ($ImportAudio) { $options.ArgumentList = '"' + $fixture + '"' }
    $process = Start-Process @options
    # Cache the native handle before waiting. Windows PowerShell 5.1 can
    # otherwise return a null ExitCode for an already terminated process.
    $null = $process.Handle
    try {
        if (!$process.WaitForExit(90000)) { throw "$Screen did not exit within 90 seconds" }
        if ($process.ExitCode -ne 0 -or !(Test-Path -LiteralPath $env:SHENGYU_CAPTURE)) {
            throw "$Screen could not capture its window (exit $($process.ExitCode), screenshot $(Test-Path -LiteralPath $env:SHENGYU_CAPTURE))"
        }
        $frame = [Drawing.Bitmap]::FromFile($env:SHENGYU_CAPTURE)
        try {
            if ($frame.Width -lt 480 -or $frame.Height -lt 134) { throw "$Screen frame too small" }
            $colors = @{}
            for ($y = 8; $y -lt $frame.Height; $y += 23) {
                for ($x = 8; $x -lt $frame.Width; $x += 29) {
                    $colors[$frame.GetPixel($x,$y).ToArgb()] = $true
                }
            }
            if ($colors.Count -lt 12) { throw "$Screen returned a blank frame" }
            # Sample the empty sky and the lower edge of the transport at
            # relative positions so the same checks work in F11 and at high DPI.
            $light = $Screen.StartsWith('light')
            $mode = $Screen -replace '^light',''
            if ($mode -in @('now','fullscreen','wake','sleeve','browse','progress','mv')) {
                foreach ($point in @(@(0.12, 0.15),@(0.83, 0.982))) {
                    $pixel = $frame.GetPixel([int]($frame.Width * $point[0]),[int]($frame.Height * $point[1]))
                    if (($light -and $pixel.GetBrightness() -lt 0.68) -or
                        (!$light -and $pixel.GetBrightness() -gt 0.33)) {
                        throw "$Screen mismatched player background or transport at $point"
                    }
                }
            }
            if ($Screen -eq 'lightmenu') {
                $dimmed = $frame.GetPixel([int]($frame.Width * 0.11),[int]($frame.Height * 0.09))
                if ($dimmed.GetBrightness() -lt 0.72 -or $dimmed.GetBrightness() -gt 0.94) {
                    throw 'Check the light mode scrim. It should gently dim the entire background.'
                }
            }
            Write-Host "PASS $Screen $($frame.Width)x$($frame.Height)"
        } finally {
            $frame.Dispose()
        }
    } finally {
        Close-SmokeProcess $process
    }
}

function Test-FullscreenControls([string]$Theme) {
    # Compare the same stationary player before idle, after the timeout, and
    # after pointer motion. Check both controls, independently of theme colors.
    $frames = @()
    try {
        foreach ($mode in @('fullscreen','idle','wake')) {
            $frames += [Drawing.Bitmap]::FromFile((Join-Path $run "$Theme$mode.png"))
        }
        $active, $idle, $wake = $frames
        $width = $active.Width
        $height = $active.Height
        foreach ($frame in $frames) {
            if ($frame.Width -ne $width -or $frame.Height -ne $height) {
                throw 'Fullscreen dimensions changed during idle'
            }
        }
        # The exit icon is in the top left. The play button is centered.
        foreach ($box in @(@(0,0,0.14,0.14),@(0.46,0.87,0.54,1))) {
            $hidden = 0
            $restored = 0
            for ($y = [int]($height*$box[1]); $y -lt $height*$box[3]; $y += 2) {
                for ($x = [int]($width*$box[0]); $x -lt $width*$box[2]; $x += 2) {
                    $a = $active.GetPixel($x,$y).GetBrightness()
                    $b = $idle.GetPixel($x,$y).GetBrightness()
                    if ([Math]::Abs($a - $b) -gt 0.15) {
                        $hidden++
                        if ([Math]::Abs($a - $wake.GetPixel($x,$y).GetBrightness()) -lt 0.05) {
                            $restored++
                        }
                    }
                }
            }
            if ($hidden -lt 5 -or $restored -lt 0.95*$hidden) {
                throw "$Theme fullscreen controls did not hide and return at $box ($hidden hidden, $restored restored)"
            }
        }
        Write-Host "PASS ${Theme}fullscreen exit button and transport hide together and return on pointer motion"
    } finally {
        foreach ($frame in $frames) { $frame.Dispose() }
    }
}

function Wait-ShengyuWindow([IntPtr]$Window, [string]$Bounds, [int]$Corner, [bool]$Zoomed) {
    for ($n = 0; $n -lt 100; $n++) {
        $size = [ShengyuSmokeWindow]::WindowBounds($Window)
        $mode = [ShengyuSmokeWindow]::Corner($Window)
        $zoom = [ShengyuSmokeWindow]::IsZoomed($Window)
        # Earlier Windows releases do not expose DWMWA_WINDOW_CORNER_PREFERENCE.
        if ((!$Bounds -or $Bounds -eq $size) -and ($mode -lt 0 -or $mode -eq $Corner) -and
            ($zoom -eq $Zoomed -or $Bounds -eq [ShengyuSmokeWindow]::DisplayBounds($Window))) { return }
        Start-Sleep -Milliseconds 100
    }
    throw "Window state mismatch. Expected $Bounds corner $Corner maximized $Zoomed, got $size corner $mode maximized $zoom."
}

function Test-ShengyuWindow([IntPtr]$Window) {
    Wait-ShengyuWindow $Window '' 2 $false
    for ($n = 0; $n -lt 100 -and ![ShengyuSmokeWindow]::IsWorkAreaCentered($Window,2); $n++) {
        Start-Sleep -Milliseconds 100
    }
    if (![ShengyuSmokeWindow]::IsWorkAreaCentered($Window,2)) {
        throw "Startup window is not centered in the monitor work area. Window $([ShengyuSmokeWindow]::WindowBounds($Window)), work area $([ShengyuSmokeWindow]::WorkBounds($Window))."
    }
    $original = [ShengyuSmokeWindow]::WindowBounds($Window)
    $display = [ShengyuSmokeWindow]::DisplayBounds($Window)
    Write-Host "PASS startup centered within 2 pixels of work area $([ShengyuSmokeWindow]::WorkBounds($Window))"
    [void][ShengyuSmokeWindow]::ShowWindowAsync($Window,3)
    Wait-ShengyuWindow $Window '' 1 $true
    [void][ShengyuSmokeWindow]::ShowWindowAsync($Window,9)
    Wait-ShengyuWindow $Window $original 2 $false
    Write-Host "PASS maximize and restore, corner preference $([ShengyuSmokeWindow]::Corner($Window))"
    [ShengyuSmokeWindow]::Key($Window,0x4e) # N
    Start-Sleep -Milliseconds 300
    [ShengyuSmokeWindow]::Key($Window,0x7a) # F11
    Wait-ShengyuWindow $Window $display 1 $false
    Start-Sleep -Milliseconds 3500 # Escape must also work after the controls fade out.
    [ShengyuSmokeWindow]::Key($Window,0x1b) # Escape
    Wait-ShengyuWindow $Window $original 2 $false
    Write-Host "PASS F11 filled monitor $display and Escape restored $original"
    $moved = [ShengyuSmokeWindow]::MoveWithinWorkArea($Window)
    if ($moved -ne $original) {
        Wait-ShengyuWindow $Window $moved 2 $false
        # Let this window process its own move event before toggling fullscreen.
        Start-Sleep -Milliseconds 300
        [ShengyuSmokeWindow]::Key($Window,0x7a)
        Wait-ShengyuWindow $Window $display 1 $false
        [ShengyuSmokeWindow]::Key($Window,0x1b)
        Wait-ShengyuWindow $Window $moved 2 $false
        Write-Host "PASS F11 and Escape retained the manually moved position $moved"
    }
}

function Test-ShengyuInstance {
    $env:SHENGYU_CAPTURE = $null
    $env:SHENGYU_SCREEN = $null
    $env:SHENGYU_RUST_HOME = Join-Path $run 'handoff'
    $windowPath = Join-Path $env:SHENGYU_RUST_HOME 'running-window.json'
    if (!('ShengyuSmokeWindow' -as [type])) {
        Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class ShengyuSmokeWindow {
    [StructLayout(LayoutKind.Sequential)] public struct Bounds {
        public int Left,Top,Right,Bottom;
        public override string ToString() { return string.Format("{0},{1}:{2}x{3}",Left,Top,Right-Left,Bottom-Top); }
    }
    [StructLayout(LayoutKind.Sequential)] struct Monitor {
        public int Size; public Bounds Area,Work; public int Flags;
    }
    [DllImport("user32.dll")] public static extern bool IsZoomed(IntPtr hwnd);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr hwnd, out Bounds rect);
    [DllImport("user32.dll")] static extern IntPtr MonitorFromWindow(IntPtr hwnd, int flags);
    [DllImport("user32.dll")] static extern bool GetMonitorInfoW(IntPtr h,ref Monitor info);
    [DllImport("user32.dll")] static extern uint MapVirtualKeyW(uint key, uint type);
    [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr hwnd, int attr, out int value, int size);
    public static int Corner(IntPtr hwnd) {
        int value;
        return DwmGetWindowAttribute(hwnd, 33, out value, 4) == 0 ? value : -1;
    }
    public static string WindowBounds(IntPtr hwnd) {
        Bounds r;
        if (!GetWindowRect(hwnd,out r)) throw new Exception("Cannot inspect app window");
        return r.ToString();
    }
    static Monitor WindowMonitor(IntPtr hwnd) {
        Monitor info=new Monitor();
        info.Size=Marshal.SizeOf(typeof(Monitor));
        if (!GetMonitorInfoW(MonitorFromWindow(hwnd,2),ref info)) throw new Exception("Cannot inspect monitor");
        return info;
    }
    public static string DisplayBounds(IntPtr hwnd) { return WindowMonitor(hwnd).Area.ToString(); }
    public static string WorkBounds(IntPtr hwnd) { return WindowMonitor(hwnd).Work.ToString(); }
    public static bool IsWorkAreaCentered(IntPtr hwnd,int tolerance) {
        Bounds r;
        if (!GetWindowRect(hwnd,out r)) throw new Exception("Cannot inspect app window");
        Bounds work=WindowMonitor(hwnd).Work;
        return Math.Abs((long)r.Left+r.Right-work.Left-work.Right)<=2L*tolerance &&
            Math.Abs((long)r.Top+r.Bottom-work.Top-work.Bottom)<=2L*tolerance;
    }
    [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr hwnd,IntPtr after,int x,int y,int width,int height,uint flags);
    public static string MoveWithinWorkArea(IntPtr hwnd) {
        Bounds r;
        if (!GetWindowRect(hwnd,out r)) throw new Exception("Cannot inspect app window");
        Bounds work=WindowMonitor(hwnd).Work;
        int width=r.Right-r.Left,height=r.Bottom-r.Top;
        int x=Math.Max(work.Left,Math.Min(work.Right-width,r.Left+31));
        int y=Math.Max(work.Top,Math.Min(work.Bottom-height,r.Top+23));
        if (!SetWindowPos(hwnd,IntPtr.Zero,x,y,0,0,0x15)) throw new Exception("Cannot move the isolated app window");
        r.Left=x;r.Top=y;r.Right=x+width;r.Bottom=y+height;
        return r.ToString();
    }
    public static void Key(IntPtr hwnd,uint code) {
        // Directed at this test window only. Never send global input.
        int scan=((int)MapVirtualKeyW(code,0)<<16)|1;
        PostMessageW(hwnd,0x100,(IntPtr)code,(IntPtr)scan);
        PostMessageW(hwnd,0x101,(IntPtr)code,(IntPtr)(scan|unchecked((int)0xc0000000)));
    }
    [DllImport("user32.dll", CharSet=CharSet.Unicode, ExactSpelling=true)]
    public static extern int GetWindowTextW(IntPtr hwnd, System.Text.StringBuilder buffer, int size);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hwnd);
    [DllImport("user32.dll")] public static extern bool ShowWindowAsync(IntPtr hwnd,int cmd);
    [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr hwnd,uint msg,IntPtr w,IntPtr l);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hwnd,out uint owner);
}
"@
    }
    $primary = Start-Process -FilePath $app -PassThru -WindowStyle Hidden -RedirectStandardError (Join-Path $run 'primary.log')
    $null = $primary.Handle
    $secondary = $null
    try {
        for ($n = 0; $n -lt 450 -and !$primary.HasExited -and !(Test-Path -LiteralPath $windowPath); $n++) {
            Start-Sleep -Milliseconds 100
        }
        if (!(Test-Path -LiteralPath $windowPath)) { throw 'Missing primary window announcement' }
        $details = Get-Content -LiteralPath $windowPath -Raw -Encoding UTF8 | ConvertFrom-Json
        $window = [IntPtr]$details[1]
        [uint32]$owner = 0
        [void][ShengyuSmokeWindow]::GetWindowThreadProcessId($window,[ref]$owner)
        if ($primary.Id -ne $details[0] -or $primary.Id -ne $owner) { throw 'Window owner mismatch' }
        for ($n = 0; $n -lt 100 -and ![ShengyuSmokeWindow]::IsWindowVisible($window); $n++) {
            Start-Sleep -Milliseconds 100
        }
        if (![ShengyuSmokeWindow]::IsWindowVisible($window)) { throw 'Primary window is not visible' }
        $title = [Text.StringBuilder]::new(128)
        [void][ShengyuSmokeWindow]::GetWindowTextW($window,$title,$title.Capacity)
        $appName = -join ([char[]]@(0x58f0,0x5c7f,0x97f3,0x4e50))
        if ($title.ToString() -cne $appName) { throw "Unexpected window title $title" }
        Write-Host 'PASS native window title'
        Test-ShengyuWindow $window
        [void][ShengyuSmokeWindow]::ShowWindowAsync($window,0)
        for ($n = 0; $n -lt 50 -and [ShengyuSmokeWindow]::IsWindowVisible($window); $n++) {
            Start-Sleep -Milliseconds 100
        }
        if ([ShengyuSmokeWindow]::IsWindowVisible($window)) { throw 'Could not hide isolated test window' }
        $secondary = Start-Process -FilePath $app -ArgumentList ('"' + $fixture + '"') -PassThru -WindowStyle Hidden -RedirectStandardError (Join-Path $run 'secondary.log')
        $null = $secondary.Handle
        if (!$secondary.WaitForExit(20000) -or $secondary.ExitCode -ne 0) { throw 'Second instance did not forward' }
        for ($n = 0; $n -lt 300 -and !$primary.HasExited; $n++) {
            if ([ShengyuSmokeWindow]::IsWindowVisible($window) -and (Test-FixtureSaved $env:SHENGYU_RUST_HOME)) { break }
            Start-Sleep -Milliseconds 100
        }
        if ($primary.HasExited -or $n -ge 300) { throw 'Failed to restore and import into primary window' }
        Write-Host 'PASS restored hidden window and transferred one Unicode file'
        [void][ShengyuSmokeWindow]::PostMessageW($window,0x0010,[IntPtr]::Zero,[IntPtr]::Zero)
        if (!$primary.WaitForExit(20000) -or $primary.ExitCode -ne 0 -or (Test-Path -LiteralPath $windowPath)) {
            throw 'Primary instance failed to close cleanly'
        }
        Write-Host 'PASS clean exit and lock release'
    } finally {
        Close-SmokeProcess $secondary
        Close-SmokeProcess $primary
    }
}

try {
    Add-Type -AssemblyName System.Drawing
    Write-Host "Isolated smoke test files and screenshots in $run"
    $env:SHENGYU_RUST_HOME = $profileRoot
    New-SilentFixture
    Invoke-ShengyuScreen 'library' -ImportAudio
    if (!(Test-FixtureSaved $profileRoot)) { throw 'Unicode audio and sidecar import failed' }
    $screens = @('home','now')
    if ($AllScreens) {
        $screens += @('fullscreen','idle','wake','sleeve','mini','browse','progress','douyin','daily','dailysongs','stories','latest','report','radio','settings','charts',
            'time','favorites','search','searchbox','versions','lyrics','queue','menu','poster',
            'eq','mv','artist','album','new','metadata','light','lightnow','lightfullscreen','lightidle','lightwake','lightsleeve',
            'lightmini','lightbrowse','lightprogress','lightversions','lightlyrics','lightqueue','lightmenu','lightposter',
            'lighteq','lightmv','lightsearchbox','lightnew','lightmetadata','lightsettings')
    }
    foreach ($screen in $screens) { Invoke-ShengyuScreen $screen }
    if ($AllScreens) {
        Test-FullscreenControls ''
        Test-FullscreenControls 'light'
    }
    if (!(Test-FixtureSaved $profileRoot)) { throw 'Restart did not retain the imported track' }
    Write-Host 'PASS local track and LRC survived restart'
    if ($SingleInstance) { Test-ShengyuInstance }
} finally {
    $env:SHENGYU_RUST_HOME = $previousHome
    $env:SHENGYU_SCREEN = $previousScreen
    $env:SHENGYU_CAPTURE = $previousCapture
}
