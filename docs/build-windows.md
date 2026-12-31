# Building, running and testing on Windows

> **Status of this page:** `cargo fmt --check`, `cargo clippy --workspace
> --all-targets`, `cargo test --workspace` and `cargo build -p teto-app` passed
> on Windows 11. From an empty `target`, clippy takes about 5 minutes, the tests 9 and
> the build 3 and a half. `cargo run`, hot reload and the profiler alias were not run.

## The toolchain

- **GNU toolchain**, not MSVC:
  - `RUSTUP_TOOLCHAIN=stable-x86_64-pc-windows-gnu`
  - build target `--target x86_64-pc-windows-gnu`
- **WinLibs MinGW bin on `PATH`** — installed via
  `winget install BrechtSanders.WinLibs.POSIX.UCRT`.
- **`GPUI_FXC_PATH`** points at the Windows SDK 10.0.26100.0 x64 `fxc.exe`
  (needed by GPUI's D3D11 shader compilation; AGENTS.md notes that without
  the SDK `cargo check -p teto-app` stops in gpui's build script while
  other crates check without it).
- **The flags for `rustc`**, in `CARGO_ENCODED_RUSTFLAGS`: `-C linker=rust-lld -C link-self-contained=yes -l shell32 -l ole32 -l oleaut32 -C link-arg=<combase stub static lib>`, and
  three `--remap-path-prefix`. Without those the program names the folders it was built in, the
  Windows user among them, thousands of times: never share one built another way.
- Debug builds additionally pass
  `--config 'profile.dev.package.gpui.debug-assertions=false'`
  to avoid a duplicate accessibility-node panic.
- Package name: **`teto-app`** (`crates/app`), whose program is `teto.exe`.

### The combase stub (read before linking)

The stub stands in for two combase error APIs that the self-contained GNU import
libraries lack. `build.ps1` holds its source and compiles it once into
`target\combase-stub\libcombase_stub.a`. Always link that one: a copy at another path
changes the flags, and so rebuilds everything.

## Environment setup (PowerShell, per session)

`. .\scripts\cargo-env.ps1` sets all of this, and `$flags` for the commands below. By
hand it is:

```powershell
$env:RUSTUP_TOOLCHAIN = "stable-x86_64-pc-windows-gnu"
$env:RUSTC_WRAPPER = ""
$env:CARGO_INCREMENTAL = "0"
$env:GPUI_FXC_PATH = "<Windows Kits>\10\bin\10.0.26100.0\x64\fxc.exe"  # x64 fxc.exe from SDK 10.0.26100.0
Remove-Item Env:RUSTFLAGS -ErrorAction SilentlyContinue
$env:CARGO_ENCODED_RUSTFLAGS = @("-C", "linker=rust-lld", "-C", "link-self-contained=yes", "-l", "shell32", "-l", "ole32", "-l", "oleaut32",
  "-C", "link-arg=<repository>\target\combase-stub\libcombase_stub.a", "--remap-path-prefix=<repository>=/build",
  "--remap-path-prefix=$env:USERPROFILE\.cargo=/cargo", "--remap-path-prefix=$(rustc --print sysroot)=/rust") -join [char]0x1f
# WinLibs MinGW bin must be on PATH (winget BrechtSanders.WinLibs.POSIX.UCRT)
$flags = "--target", "x86_64-pc-windows-gnu", "--config", "profile.dev.package.gpui.debug-assertions=false"
```

Notes:

- `rust-toolchain.toml` pins channel `1.100.0` with cargo/rustc/rustfmt/
  clippy/rust-analyzer/rust-src. `RUSTUP_TOOLCHAIN` (above) is the override
  this recipe uses; the interplay is **unverified** here — if the pinned
  channel resolves to an MSVC host instead, the env var is the first thing
  to check.
- Keeping `RUSTC_WRAPPER=` empty (AGENTS.md) keeps sccache out of the build.

## One build folder, one set of flags

- Everything is built in the single `target` folder of the repository, with the same
  `--target`, `--config`, `rustc` flags and `CARGO_INCREMENTAL=0` every time. Any
  difference rebuilds every dependency beside the first ones. `build.ps1` and
  `scripts/cargo-env.ps1` set the same values; change them together.
- There is no incremental cache: it grows by gigabytes and is never emptied. The price
  is that a changed crate is compiled again whole.
- While working, check only the crate that changed: `cargo check -p <crate>` or
  `cargo test -p <crate> --lib <test>`, with the flags.
- Run one full check at the end, once everything is merged: `cargo fmt --check`, clippy,
  the tests, then the build. After a small fix, run again only what it touched.
- A temporary worktree, and any extra target folder, is deleted as soon as its work is
  merged.
- `build-linux.ps1` builds the Linux version here too, in the same `target`, and leaves
  this build fresh ([build-linux.md](build-linux.md)).

## Commands

Repo-standard commands (from `AGENTS.md`, not re-run for these docs):

```sh
cargo run --locked --package teto-app
cargo fmt
cargo check --workspace
cargo test --workspace
cargo clippy --workspace --all-targets
```

With the GNU recipe, add `$flags`, e.g.:

```powershell
cargo run --locked --package teto-app $flags
```

(Targeted checks/tests to keep iterations short — names verified against the
code; results **unverified**):

```powershell
cargo test --locked -p teto $flags   # copied backend + its unit tests
cargo test --locked -p state $flags  # incl. the mock-Jellyfin poll test in state::teto::tests
cargo check --locked -p teto-app $flags  # needs GPUI_FXC_PATH (see above)
```

Other AGENTS.md-provided flows (unverified with the GNU recipe):

- Hot reload: `RUSTC_WRAPPER= dx serve --hot-patch --package teto-app --features hot-reload` (a changed struct layout, dependency, gpui or `Cargo.toml` needs a restart with `r` in the dx console).
- Profiler alias: `cargo prof` (`.cargo/config.toml`: `run --release --package teto-app --features profiler`).
- GPUI patching during development: see the "Patching gpui" section of `AGENTS.md` (ignored `vendor/gpui`, never committed).

## Tests that talk to real services (ignored by default)

Several tests in `crates/teto` are `#[ignore]`d live tests (**unverified**
here; names/mechanics read from the test code):

- `media::jellyfin::polls_a_real_server_when_environment_is_configured` —
  needs `TETO_JELLYFIN_URL` and `TETO_JELLYFIN_API_KEY` in the environment;
  reports only pass/fail counts, never the key.
- The others ask AniList, Nautiljon's public pages, Anime News Network, GitHub or `pool.ntp.org`,
  read the desktop, or start a muted mpv. None signs in to an account.

Run them only deliberately, e.g. `cargo test -p teto $flags -- --ignored <name>`.

## What could differ from the above

- An MSVC-target build (the usual one) is **not**
  documented here and was never tried: the GNU recipe above is the one in use.
- `dx serve --hot-patch` and the `prof` alias come from AGENTS.md/.cargo
  config; whether they work under the GNU toolchain + combase stub is
  unverified.
