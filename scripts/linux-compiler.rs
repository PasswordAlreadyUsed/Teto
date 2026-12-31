//! What cargo runs as the C compiler, the archiver and the linker of the Linux version. It calls Zig,
//! which brings its own Linux headers and C library, so that nothing of Linux has to be installed.
//!
//! `build-linux.ps1` compiles this file once into `target\linux-tools\bin`, under three names:
//! `cc.exe`, `c++.exe` and `ar.exe`. Zig does not take everything the crates and rustc write for
//! GCC, and a program is used rather than a .cmd file because the paths may hold spaces.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, exit};

/// The computer the program runs on: the oldest C library it accepts is the one of 2018.
const TARGET: &str = "x86_64-linux-gnu.2.28";

fn main() {
    let me = env::current_exe().expect("cannot find this program");
    let tools = me
        .ancestors()
        .nth(2)
        .expect("this program is in a folder")
        .to_path_buf();
    let role = me
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let given: Vec<String> = env::args().skip(1).collect();

    let mut zig = Command::new(tools.join("zig").join("zig.exe"));
    // Zig keeps what it compiled for itself. It goes with the tools, not in the user's folder.
    zig.env("ZIG_GLOBAL_CACHE_DIR", tools.join("cache"));
    zig.env("ZIG_LOCAL_CACHE_DIR", tools.join("cache"));
    match role.as_str() {
        "ar" => {
            zig.arg("ar").args(given);
        }
        _ => compile(&mut zig, &role, &tools, given),
    }
    let status = zig
        .status()
        .expect("cannot start Zig: run build-linux.ps1 -Install");
    exit(status.code().unwrap_or(1));
}

fn compile(zig: &mut Command, role: &str, tools: &Path, given: Vec<String>) {
    let mut list = None;
    let mut args = Vec::new();
    for arg in given {
        match arg.strip_prefix('@') {
            // A command too long for Windows comes in a file, one argument a line.
            Some(file) => {
                let text = fs::read_to_string(file).expect("cannot read the list of arguments");
                args.extend(text.lines().map(unescaped));
                list = Some(PathBuf::from(format!("{file}.zig")));
            }
            None => args.push(arg),
        }
    }
    let links = !args
        .iter()
        .any(|arg| matches!(arg.as_str(), "-c" | "-E" | "-S"));
    let args = accepted(args, &tools.join("inside").join("lib"));

    zig.arg(role)
        .args(["-target", TARGET, "-fno-sanitize=undefined", "-g0"]);
    match links {
        true => {
            zig.arg("-O2");
        }
        // Where this computer keeps its files is nobody's business.
        false => {
            for (folder, name) in folders(tools) {
                for folder in [folder.replace('\\', "/"), folder] {
                    zig.arg(format!("-ffile-prefix-map={folder}={name}"));
                }
            }
        }
    }
    match list {
        Some(file) => {
            let quoted: Vec<String> = args
                .iter()
                .map(|arg| format!("\"{}\"", arg.replace('\\', "/")))
                .collect();
            fs::write(&file, quoted.join("\n")).expect("cannot write the list of arguments");
            zig.arg(format!("@{}", file.display()));
        }
        None => {
            zig.args(args);
        }
    }
}

/// Undoes what rustc does to an argument it writes in a file: a backslash before some characters.
fn unescaped(line: &str) -> String {
    let mut text = String::new();
    let mut characters = line.chars();
    while let Some(character) = characters.next() {
        text.push(match character {
            '\\' => characters.next().unwrap_or('\\'),
            other => other,
        });
    }
    text
}

/// The arguments without those meant for GCC alone, and with the libraries that go inside the program.
fn accepted(args: Vec<String>, inside: &Path) -> Vec<String> {
    let mut unwinds = false;
    let mut kept = Vec::new();
    for arg in args {
        if arg.starts_with("--target=") || arg == "-m64" || arg == "-Wl,-O1" {
            continue;
        }
        // The part of GCC that unwinds a panic is a library of the computer. Zig has another one,
        // which goes inside the program.
        if matches!(arg.as_str(), "-lgcc_s" | "-lgcc_eh" | "-lgcc") {
            if !unwinds {
                kept.push("-lunwind".to_owned());
            }
            unwinds = true;
            continue;
        }
        // Zig would look for a shared library, and never for the one built here.
        if let Some(name) = arg.strip_prefix("-l") {
            let built = inside.join(format!("lib{name}.a"));
            if built.exists() {
                kept.push(built.display().to_string());
                continue;
            }
        }
        kept.push(arg);
    }
    kept
}

/// The folders of this computer a source file may be in, and what the program calls them.
fn folders(tools: &Path) -> Vec<(String, &'static str)> {
    let mut folders = Vec::new();
    if let Some(project) = tools.ancestors().nth(2) {
        folders.push((project.display().to_string(), "/build"));
    }
    let cargo = env::var_os("CARGO_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("USERPROFILE").map(|home| Path::new(&home).join(".cargo")));
    if let Some(cargo) = cargo {
        folders.push((cargo.display().to_string(), "/cargo"));
    }
    folders
}
