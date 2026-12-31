<#
.SYNOPSIS
    Builds Teto for Linux on Windows, and leaves one file to send to
    someone who will try it: teto-linux, the program with the libraries
    it needs inside.

.DESCRIPTION
    Nothing is downloaded unless -Install is given. The program is checked, and
    not left when something is wrong with it, but it cannot be started here. The
    tools are in target\linux-tools and stay there for the next build, until
    -Remove deletes them.

    It needs Python 3.11 or later, besides what the Windows version needs.

.EXAMPLE
    powershell -ExecutionPolicy Bypass -File .\build-linux.ps1 -Install
    powershell -ExecutionPolicy Bypass -File .\build-linux.ps1
    powershell -ExecutionPolicy Bypass -File .\build-linux.ps1 -Remove
#>
[CmdletBinding()]
param(
    # Download the tools and the sources first (about 140 MB), then build. Needed
    # once, and again when a version of theirs changes.
    [switch]$Install,
    # Delete the tools and everything compiled for Linux.
    [switch]$Remove,
    # Where the file goes: by default the "essai" folder beside the project.
    [string]$Out = ''
)

$ErrorActionPreference = 'Stop'
$triple = 'x86_64-unknown-linux-gnu'
$tools = Join-Path $PSScriptRoot 'target\linux-tools'
$bin = Join-Path $tools 'bin'
$compiled = Join-Path $PSScriptRoot "target\$triple"
$scripts = Join-Path $PSScriptRoot 'scripts'
if (-not $Out) { $Out = Join-Path (Split-Path -Parent $PSScriptRoot) 'essai' }
$Out = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Out)

function Invoke-Tool([string]$Name, [string[]]$Arguments) {
    & $Name @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$Name stopped with code $LASTEXITCODE" }
}

# The program cargo runs as the C compiler and the linker.
function Update-Compiler {
    $source = Join-Path $scripts 'linux-compiler.rs'
    $sum = (Get-FileHash -LiteralPath $source).Hash
    $kept = Join-Path $bin 'source'
    if ((Test-Path -LiteralPath $kept) -and (Get-Content -LiteralPath $kept) -eq $sum) { return }
    New-Item -ItemType Directory -Force $bin | Out-Null
    Invoke-Tool 'rustc' @('--edition', '2024', '-O', '-C', 'strip=symbols', $source, '-o', "$bin\cc.exe")
    Copy-Item -LiteralPath "$bin\cc.exe" "$bin\c++.exe"
    Copy-Item -LiteralPath "$bin\cc.exe" "$bin\ar.exe"
    Set-Content -LiteralPath $kept $sum
}

# What cargo has to know, in a file of its own: a variable such as CFLAGS would reach the Windows
# build too, and make it compile everything again.
function Write-Settings {
    $cargo = $env:CARGO_HOME
    if (-not $cargo) { $cargo = Join-Path $env:USERPROFILE '.cargo' }
    $flags = @(
        '-L', "$tools\inside\lib",
        '-C', 'linker-features=-lld',
        '-C', 'strip=symbols',
        # No folder of this computer is named in the program.
        "--remap-path-prefix=$PSScriptRoot=/build",
        "--remap-path-prefix=$cargo=/cargo",
        "--remap-path-prefix=$((& rustc --print sysroot).Trim())=/rust"
    )
    # The crates for the keyboard and X11 only name their library, so what these need is added.
    foreach ($library in 'xkbcommon-x11', 'xkbcommon', 'xcb-xkb', 'xcb') { $flags += @('-C', "link-arg=-l$library") }
    $text = @(
        "[target.$triple]",
        "linker = $(ConvertTo-Json "$bin\cc.exe")",
        "rustflags = [$(($flags | ForEach-Object { ConvertTo-Json $_ }) -join ', ')]",
        # Said here, the crates do not look for these with pkg-config, which Windows lacks.
        "[target.$triple.fontconfig]",
        'rustc-link-lib = ["fontconfig"]',
        "[target.$triple.freetype]",
        'rustc-link-lib = ["freetype", "expat"]',
        '[env]',
        "CC_x86_64_unknown_linux_gnu = $(ConvertTo-Json "$bin\cc.exe")",
        "CXX_x86_64_unknown_linux_gnu = $(ConvertTo-Json "$bin\c++.exe")",
        "AR_x86_64_unknown_linux_gnu = $(ConvertTo-Json "$bin\ar.exe")"
    ) -join "`n"
    [IO.File]::WriteAllText("$tools\cargo.toml", "$text`n")
}

$names = 'RUSTUP_TOOLCHAIN', 'RUSTC_WRAPPER', 'CARGO_INCREMENTAL', 'CARGO_TARGET_DIR', 'PATH',
    'GPUI_FXC_PATH', 'RUSTFLAGS', 'CARGO_ENCODED_RUSTFLAGS'
$before = @{}
foreach ($name in $names) { $before[$name] = [Environment]::GetEnvironmentVariable($name) }
Push-Location -LiteralPath $PSScriptRoot
try {
    # The same settings as the Windows build, which shares the parts that run on this computer.
    . (Join-Path $scripts 'cargo-env.ps1')
    Remove-Item Env:RUSTFLAGS, Env:CARGO_ENCODED_RUSTFLAGS -ErrorAction SilentlyContinue

    if ($Remove) {
        foreach ($folder in $tools, $compiled) {
            if (Test-Path -LiteralPath $folder) { Remove-Item -LiteralPath $folder -Recurse -Force }
        }
        if ((& rustup target list --installed) -contains $triple) { Invoke-Tool 'rustup' @('target', 'remove', $triple) }
        'The Linux tools and what they compiled are deleted.'
        return
    }

    $python = Get-Command python -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($python) { & $python.Source -I -c 'import sys; sys.exit(sys.version_info < (3, 11))' }
    if (-not $python -or $LASTEXITCODE -ne 0) { throw 'Python 3.11 or later is needed, on PATH.' }
    $libraries = Join-Path $scripts 'linux-libraries.py'

    if ($Install) {
        Invoke-Tool 'rustup' @('target', 'add', $triple)
        Invoke-Tool $python.Source @('-I', $libraries, $tools, 'download')
        Invoke-Tool 'cargo' @('fetch', '--locked', '--target', $triple)
    }
    if (-not (Test-Path -LiteralPath "$tools\zig\version") -or (& rustup target list --installed) -notcontains $triple) {
        throw 'The Linux tools are not there: run build-linux.ps1 -Install, which downloads them.'
    }

    Update-Compiler
    Invoke-Tool $python.Source @('-I', $libraries, $tools, 'build')
    Write-Settings
    Invoke-Tool 'cargo' @('build', '--release', '--locked', '--offline', '--jobs', '4', '--package', 'teto-app',
        '--target', $triple, '--config', "$tools\cargo.toml")

    $program = Join-Path $compiled 'release\teto'
    & $python.Source -I (Join-Path $scripts 'linux-check.py') $program $env:USERNAME $PSScriptRoot $env:USERPROFILE
    if ($LASTEXITCODE -ne 0) { throw 'The program is not fit to be given: nothing was left.' }

    $file = Join-Path $Out 'teto-linux'
    if (Test-Path -LiteralPath $file -PathType Container) { throw "$file is a folder: nothing was left." }
    New-Item -ItemType Directory -Force $Out | Out-Null
    Copy-Item -LiteralPath $program $file -Force
    "made $file ($([math]::Round((Get-Item -LiteralPath $file).Length / 1MB)) MB)"
} finally {
    Pop-Location
    foreach ($name in $names) { [Environment]::SetEnvironmentVariable($name, $before[$name]) }
}
