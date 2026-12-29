[CmdletBinding()]
param([switch]$Check, [switch]$BuildOnly, [switch]$Quiet)

$ErrorActionPreference = 'Stop'
$projectRoot = Split-Path -Parent $PSScriptRoot
$binary = Join-Path $projectRoot 'dist\shengyu.exe'
$log = Join-Path $projectRoot 'dist\launcher.log'
$previousDirectory = Get-Location
try {
    if ($Check -and $BuildOnly) { throw 'Use either -Check or -BuildOnly.' }
    Set-Location -LiteralPath $projectRoot
    $cargo = Get-Command cargo.exe -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
    $ready = Test-Path -LiteralPath $binary -PathType Leaf
    if ($Check) {
        if ($ready) {
            if (-not $Quiet) { Write-Host "Ready to run $binary" }
        } elseif ($cargo) {
            & $cargo.Source metadata --locked --no-deps --format-version 1 | Out-Null
            if ($LASTEXITCODE -ne 0) { throw 'Cargo could not read the project.' }
            if (-not $Quiet) { Write-Host 'Rust workspace ready to build.' }
        } else {
            throw 'Install the Rust toolchain or place a Windows build in dist\shengyu.exe.'
        }
        exit 0
    }
    if ($BuildOnly -or -not $ready) {
        if (-not $cargo) { throw 'Cargo not found. Install Rust to build the app.' }
        $metadata = & $cargo.Source metadata --locked --no-deps --format-version 1 | ConvertFrom-Json
        if ($LASTEXITCODE -ne 0) { throw 'Cannot resolve the Cargo workspace.' }
        & $cargo.Source build --locked --release
        if ($LASTEXITCODE -ne 0) { throw 'Cargo build failed. Run start.bat -BuildOnly for details.' }
        $result = Join-Path $metadata.target_directory 'release\shengyu.exe'
        [void][IO.Directory]::CreateDirectory((Split-Path -Parent $binary))
        Copy-Item -LiteralPath $result -Destination $binary -Force
    }
    if (-not $BuildOnly) {
        Start-Process -FilePath $binary -WorkingDirectory $projectRoot -WindowStyle Normal
    }
} catch {
    $message = $_.Exception.Message
    if (-not $Quiet) { [Console]::Error.WriteLine($message) }
    [void][IO.Directory]::CreateDirectory((Split-Path -Parent $log))
    Add-Content -LiteralPath $log -Value ("[{0}] {1}" -f (Get-Date -Format s), $message) -Encoding UTF8
    exit 1
} finally {
    Set-Location -LiteralPath $previousDirectory.Path
}
