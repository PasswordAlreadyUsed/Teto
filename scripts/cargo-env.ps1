# The settings of build.ps1, to the letter, for any other cargo command:
#   . .\scripts\cargo-env.ps1; cargo test -p teto $flags
# A difference between the two files rebuilds every dependency.
$env:RUSTUP_TOOLCHAIN='stable-x86_64-pc-windows-gnu'
$env:RUSTC_WRAPPER=''
$env:CARGO_INCREMENTAL='0'
Remove-Item Env:CARGO_TARGET_DIR -ErrorAction SilentlyContinue
$repo=Split-Path -Parent $PSScriptRoot; Set-Location $repo
$wl=(Get-ChildItem "$env:LOCALAPPDATA\Microsoft\WinGet\Packages\BrechtSanders.WinLibs.POSIX.UCRT_*\mingw64\bin" | Select-Object -First 1).FullName
$env:PATH="$wl;$env:PATH"
$env:GPUI_FXC_PATH='C:\Program Files (x86)\Windows Kits\10\bin\10.0.26100.0\x64\fxc.exe'
$stubDir="$repo\target\combase-stub"; $stubA="$stubDir\libcombase_stub.a"
$env:RUSTFLAGS='-C linker=rust-lld -C link-self-contained=yes'
if (-not (Test-Path $stubA)) {
  $text=Get-Content "$repo\build.ps1" -Raw
  if ($text -notmatch "(?s)@'\r?\n(.*?)\r?\n'@ \| Set-Content -LiteralPath \`$stubRs") { throw 'stub source not found in build.ps1' }
  New-Item -ItemType Directory -Force $stubDir | Out-Null
  $Matches[1] | Set-Content "$stubDir\combase_stub.rs" -Encoding ASCII
  rustc --edition 2021 --crate-type staticlib "$stubDir\combase_stub.rs" -o $stubA --target x86_64-pc-windows-gnu
}
# The program names no folder of this computer, so not its user either. In the encoded form a
# folder may hold a space.
Remove-Item Env:RUSTFLAGS -ErrorAction SilentlyContinue
$cargoHome=if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
$env:CARGO_ENCODED_RUSTFLAGS=@('-C','linker=rust-lld','-C','link-self-contained=yes','-l','shell32','-l','ole32','-l','oleaut32','-C',"link-arg=$stubA",
  "--remap-path-prefix=$repo=/build","--remap-path-prefix=$cargoHome=/cargo","--remap-path-prefix=$((& rustc --print sysroot).Trim())=/rust") -join [char]0x1f
$flags=@('--target','x86_64-pc-windows-gnu','--config','profile.dev.package.gpui.debug-assertions=false')
