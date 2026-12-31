<#
.SYNOPSIS
    Builds Teto on Windows with the GNU-toolchain recipe from
    docs/build-windows.md (x86_64-pc-windows-gnu target, GPUI_FXC_PATH,
    WinLibs MinGW on PATH, and a local combase stub).

.EXAMPLE
    powershell -ExecutionPolicy Bypass -File .\build.ps1
    powershell -ExecutionPolicy Bypass -File .\build.ps1 -Release
#>
[CmdletBinding()]
param(
    [switch]$Release
)

$ErrorActionPreference = 'Stop'
Set-Location -LiteralPath $PSScriptRoot

function Fail([string]$Message) {
    throw $Message
}

# --- Tools on PATH ---------------------------------------------------
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    Fail "cargo not found on PATH. Install Rust (https://rustup.rs) and re-run."
}
if (-not (Get-Command rustc -ErrorAction SilentlyContinue)) {
    Fail "rustc not found on PATH. Install Rust (https://rustup.rs) and re-run."
}

# --- GNU toolchain, no sccache wrapper -------------------------------
$env:RUSTUP_TOOLCHAIN = 'stable-x86_64-pc-windows-gnu'
$env:RUSTC_WRAPPER = ''
# The incremental cache grows by gigabytes and is never emptied.
$env:CARGO_INCREMENTAL = '0'

# --- GPUI_FXC_PATH: existing env var, else the documented SDK -------
function Find-Fxc {
    if ($env:GPUI_FXC_PATH -and (Test-Path -LiteralPath $env:GPUI_FXC_PATH)) {
        return $env:GPUI_FXC_PATH
    }

    $roots = @(${env:ProgramFiles(x86)}, $env:ProgramFiles) |
        Where-Object { $_ }
    $candidates = foreach ($root in $roots) {
        $pattern = Join-Path $root 'Windows Kits\10\bin\*\x64\fxc.exe'
        Get-ChildItem -Path $pattern -ErrorAction SilentlyContinue
    }
    if (-not $candidates) { return $null }

    # Prefer the documented SDK version, else the newest found.
    $documented = $candidates |
        Where-Object { $_.FullName -match '10\.0\.26100\.0\\x64\\fxc\.exe$' } |
        Select-Object -First 1
    if ($documented) { return $documented.FullName }

    return ($candidates | Sort-Object FullName -Descending |
        Select-Object -First 1).FullName
}

$fxc = Find-Fxc
if (-not $fxc) {
    Fail ("fxc.exe not found. Install the Windows SDK 10.0.26100.0 " +
        "(or set GPUI_FXC_PATH to its x64 fxc.exe); see docs/build-windows.md.")
}
$env:GPUI_FXC_PATH = $fxc
Write-Host "GPUI_FXC_PATH = $fxc"

# --- WinLibs MinGW on PATH -------------------------------------------
if (-not (Get-Command gcc -ErrorAction SilentlyContinue)) {
    $mingwBin = $null
    if ($env:LOCALAPPDATA) {
        $pattern = Join-Path $env:LOCALAPPDATA 'Microsoft\WinGet\Packages\BrechtSanders.WinLibs.POSIX.UCRT_*\mingw64\bin'
        $found = Get-ChildItem -Path $pattern -Directory -ErrorAction SilentlyContinue |
            Select-Object -First 1
        if ($found) { $mingwBin = $found.FullName }
    }
    if (-not $mingwBin) {
        Fail ("MinGW (gcc) not found on PATH. Install WinLibs with " +
            "'winget install BrechtSanders.WinLibs.POSIX.UCRT' " +
            "or put its mingw64\bin on PATH; see docs/build-windows.md.")
    }
    $env:PATH = "$mingwBin;$env:PATH"
    Write-Host "MinGW      = $mingwBin (added to PATH)"
} else {
    Write-Host "MinGW      = already on PATH ($( (Get-Command gcc).Source ))"
}

# --- Local combase stub (docs/build-windows.md) -----------------------
$targetDir = if ($env:CARGO_TARGET_DIR) {
    if ([System.IO.Path]::IsPathRooted($env:CARGO_TARGET_DIR)) {
        $env:CARGO_TARGET_DIR
    } else {
        Join-Path $PSScriptRoot $env:CARGO_TARGET_DIR
    }
} else {
    Join-Path $PSScriptRoot 'target'
}

$stubDir = Join-Path $targetDir 'combase-stub'
$stubRs  = Join-Path $stubDir 'combase_stub.rs'
$stubA   = Join-Path $stubDir 'libcombase_stub.a'

# Compile the stub before setting the -l / link-arg flags (as in scripts/cargo-env.ps1).
$env:RUSTFLAGS = '-C linker=rust-lld -C link-self-contained=yes'
if (-not (Test-Path -LiteralPath $stubA)) {
    New-Item -ItemType Directory -Force -Path $stubDir | Out-Null
    @'
#[no_mangle]
pub unsafe extern "system" fn RoOriginateErrorW(_error: i32, _message: isize) -> i32 {
    0
}

#[no_mangle]
pub unsafe extern "system" fn RoGetErrorInfo(_iid: isize, _info: isize) -> i32 {
    0
}
'@ | Set-Content -LiteralPath $stubRs -Encoding ASCII

    Write-Host "Combase stub: compiling $stubRs"
    & rustc --edition 2021 --crate-type staticlib $stubRs -o $stubA `
        --target x86_64-pc-windows-gnu
    if ($LASTEXITCODE -ne 0) {
        Fail "rustc failed to compile the combase stub (exit code $LASTEXITCODE)."
    }
}

# The program names no folder of this computer, so not its user either. In the encoded form a
# folder may hold a space.
Remove-Item Env:RUSTFLAGS -ErrorAction SilentlyContinue
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
$env:CARGO_ENCODED_RUSTFLAGS = @(
    '-C', 'linker=rust-lld', '-C', 'link-self-contained=yes',
    '-l', 'shell32', '-l', 'ole32', '-l', 'oleaut32', '-C', "link-arg=$stubA",
    "--remap-path-prefix=$PSScriptRoot=/build",
    "--remap-path-prefix=$cargoHome=/cargo",
    "--remap-path-prefix=$((& rustc --print sysroot).Trim())=/rust"
) -join [char]0x1f
Write-Host "RUSTFLAGS  = $($env:CARGO_ENCODED_RUSTFLAGS -replace [char]0x1f, ' ')"

# --- Build ------------------------------------------------------------
$profileDir = if ($Release) { 'release' } else { 'debug' }
$cargoArgs = @('build', '-p', 'teto-app', '--target', 'x86_64-pc-windows-gnu')
if ($Release) {
    $cargoArgs += '--release'
} else {
    $cargoArgs += '--config', 'profile.dev.package.gpui.debug-assertions=false'
}

Write-Host "Building teto ($profileDir)..."
& cargo @cargoArgs
if ($LASTEXITCODE -ne 0) {
    Write-Host "cargo build failed (exit code $LASTEXITCODE)." -ForegroundColor Red
    exit $LASTEXITCODE
}

$exePath = Join-Path $targetDir "x86_64-pc-windows-gnu\$profileDir\teto.exe"
if (-not (Test-Path -LiteralPath $exePath)) {
    Fail "Build reported success but the executable was not found at: $exePath"
}

# --- What the program says of this computer ----------------------------
# The libraries of Windows are linked under names made from the folder they were prepared in.
$folder = $PSScriptRoot -replace '[^A-Za-z0-9]', '_'
& objcopy --wildcard --strip-symbol "*$folder*" $exePath
if ($LASTEXITCODE -ne 0) { Fail "objcopy failed (exit code $LASTEXITCODE)." }
$text = [Text.Encoding]::GetEncoding(28591).GetString([IO.File]::ReadAllBytes($exePath))
$named = @($PSScriptRoot, $folder, $env:USERPROFILE | Where-Object {
    $text.IndexOf($_, [StringComparison]::OrdinalIgnoreCase) -ge 0
})
if ($named) {
    Write-Warning 'The program names folders of this computer: do not share it.'
} else {
    Write-Host 'The program names no folder of this computer.'
}

Write-Host ""
Write-Host "Built: $exePath"
exit 0
