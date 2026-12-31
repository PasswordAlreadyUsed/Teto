//! mpv's configuration: whether its JSON IPC is on, and the one line that turns it on.
//!
//! The file is the user's. It is read as mpv reads it (`options/parse_configfile.c` and
//! `options/path.c`), and written only by [`MpvConf::add_line`], which a caller must have asked
//! the user about first.

use std::ffi::OsString;
use std::io::Write as _;
use std::path::{Path, PathBuf};

const OPTION: &str = "input-ipc-server";
/// The name this option had, which mpv may still take.
const OLD_OPTION: &str = "input-unix-socket";
const COMMENT: &str = "# Lets teto see and control what mpv plays (mpv has to be restarted)";
const BOM: &[u8] = b"\xEF\xBB\xBF";
/// More than any configuration, so that a wrong file is not read whole.
const MAX_SIZE: u64 = 4 * 1024 * 1024;

/// What the configuration says of the IPC.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfStatus {
    /// It is on. An mpv started before the line was added still has to be restarted.
    On,
    /// The option is there, but empty, or only in a profile: it is the user's choice.
    Set { file: PathBuf },
    /// It is not there. `line` is the line [`MpvConf::add_line`] would add to `file`.
    Missing { file: PathBuf, line: String },
}

/// Why the line was not added. The file is then as it was.
#[derive(Debug)]
pub enum ConfError {
    /// The option is in the file already.
    AlreadySet,
    /// The file is not text mpv could read.
    NotText,
    /// The file changed while it was being written.
    Changed,
    File(std::io::Error),
}

impl std::fmt::Display for ConfError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::AlreadySet => f.write_str("the option is already in mpv's configuration"),
            Self::NotText => f.write_str("mpv's configuration is not UTF-8 text"),
            Self::Changed => f.write_str("mpv's configuration changed in the meantime"),
            // The kind alone: the message may quote the path.
            Self::File(error) => write!(f, "cannot use mpv's configuration ({})", error.kind()),
        }
    }
}

impl std::error::Error for ConfError {}

impl From<std::io::Error> for ConfError {
    fn from(error: std::io::Error) -> Self {
        Self::File(error)
    }
}

/// The configuration folders of one mpv.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MpvConf {
    /// The user's folder first, then those mpv reads before it.
    folders: Vec<PathBuf>,
}

/// The programs that read an `mpv.conf`, each in its own folder.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Flavor {
    Mpv,
    MpvNet,
}

impl MpvConf {
    /// The configuration of an mpv, by its executable when it is known: a `portable_config`
    /// folder beside it replaces the user's folder. `None` when the system names no folder.
    pub fn locate(program: Option<&Path>) -> Option<Self> {
        Self::find(Flavor::Mpv, program, &|name| std::env::var_os(name))
    }

    /// The configuration of a player of the list, if it has an `mpv.conf`.
    pub(super) fn of_player(player: &str, program: Option<&Path>) -> Option<Self> {
        let flavor = match player {
            "mpv" => Flavor::Mpv,
            "mpv.net" => Flavor::MpvNet,
            _ => return None,
        };
        Self::find(flavor, program, &|name| std::env::var_os(name))
    }

    fn find(
        flavor: Flavor,
        program: Option<&Path>,
        variable: &dyn Fn(&str) -> Option<OsString>,
    ) -> Option<Self> {
        let folder = |name: &str| {
            variable(name)
                .filter(|value| !value.is_empty())
                .map(PathBuf::from)
        };
        let beside = program.and_then(Path::parent);
        let portable = beside
            .map(|folder| folder.join("portable_config"))
            .filter(|folder| cfg!(windows) && folder.is_dir());
        let folders = match flavor {
            Flavor::MpvNet => vec![
                folder("MPVNET_HOME")
                    .or(portable)
                    .or_else(|| Some(folder("APPDATA")?.join("mpv.net")))?,
            ],
            Flavor::Mpv => {
                if let Some(home) = folder("MPV_HOME") {
                    return Some(Self {
                        folders: vec![home],
                    });
                }
                if cfg!(windows) {
                    let is_portable = portable.is_some();
                    let home = portable.or_else(|| Some(folder("APPDATA")?.join("mpv")))?;
                    let beside = beside.map(Path::to_path_buf);
                    let global = beside.as_ref().map(|folder| folder.join("mpv"));
                    std::iter::once(home)
                        .chain(beside)
                        .chain(global.filter(|_| !is_portable))
                        .collect()
                } else {
                    let home = folder("HOME");
                    let config = folder("XDG_CONFIG_HOME")
                        .filter(|path| path.is_absolute())
                        .or_else(|| Some(home.as_ref()?.join(".config")))?
                        .join("mpv");
                    let old = home.map(|home| home.join(".mpv"));
                    match old {
                        // mpv uses the old folder alone when only that one exists.
                        Some(old) if old.is_dir() && !config.is_dir() => vec![old],
                        old => std::iter::once(config)
                            .chain(old)
                            .chain(Some(PathBuf::from("/etc/mpv")))
                            .collect(),
                    }
                }
            }
        };
        Some(Self { folders })
    }

    /// The file [`MpvConf::add_line`] writes, whether it exists or not.
    pub fn file(&self) -> PathBuf {
        self.folders
            .first()
            .map(|folder| folder.join("mpv.conf"))
            .unwrap_or_default()
    }

    /// Whether the IPC is on, and what would turn it on. Reads the files, writes nothing.
    pub fn status(&self) -> Result<ConfStatus, ConfError> {
        if self.address().is_some() {
            return Ok(ConfStatus::On);
        }
        for folder in &self.folders {
            let file = folder.join("mpv.conf");
            if read(&file)?.is_some_and(|text| !options(&text).is_empty()) {
                return Ok(ConfStatus::Set { file });
            }
        }
        Ok(ConfStatus::Missing {
            file: self.file(),
            line: line().to_owned(),
        })
    }

    /// Adds the line, and a comment above it, at the top of the file: what comes after a
    /// `[profile]` belongs to it. Every other byte stays as it was. The file is made when there
    /// is none. mpv reads it at its next start.
    pub fn add_line(&self) -> Result<(), ConfError> {
        // The file itself, not a link to it, which writing would replace.
        let file = self.file();
        let file = std::fs::canonicalize(&file).unwrap_or(file);
        let before = read(&file)?;
        let old = before.as_deref().unwrap_or_default();
        if std::str::from_utf8(old).is_err() || old.contains(&0) {
            return Err(ConfError::NotText);
        }
        if !options(old).is_empty() {
            return Err(ConfError::AlreadySet);
        }
        let new = with_line(old);

        if let Some(folder) = file.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let temporary = file.with_file_name(format!(".mpv.conf.{}.teto", std::process::id()));
        let written = write(&file, &temporary, &new, before.as_deref());
        if written.is_err() {
            let _ = std::fs::remove_file(&temporary);
        }
        written
    }

    /// The pipe or the socket the configuration names, as this app has to open it.
    pub(super) fn address(&self) -> Option<String> {
        self.folders.iter().find_map(|folder| {
            let text = read(&folder.join("mpv.conf")).ok()??;
            // The last one counts, and an empty one turns it off.
            let value = options(&text)
                .into_iter()
                .rfind(|option| !option.in_profile)?
                .value;
            Some(self.expanded(&value))
        })?
    }

    #[cfg(windows)]
    fn expanded(&self, value: &str) -> Option<String> {
        const PIPES: &str = r"\\.\pipe\";
        match value {
            "" => None,
            value if value.starts_with(PIPES) => Some(value.to_owned()),
            value => Some(format!("{PIPES}{value}")),
        }
    }

    #[cfg(not(windows))]
    fn expanded(&self, value: &str) -> Option<String> {
        let path = if let Some(rest) = value.strip_prefix("~~/") {
            // The first folder that has it, else the user's.
            self.folders
                .iter()
                .map(|folder| folder.join(rest))
                .find(|path| path.exists())
                .or_else(|| Some(self.folders.first()?.join(rest)))?
        } else if let Some(rest) = value.strip_prefix("~~home/") {
            self.folders.first()?.join(rest)
        } else if let Some(rest) = value.strip_prefix("~/") {
            PathBuf::from(std::env::var_os("HOME")?).join(rest)
        } else {
            PathBuf::from(value)
        };
        // A relative one starts from the folder mpv was started in, which is not known.
        path.is_absolute()
            .then(|| path.to_str().map(str::to_owned))
            .flatten()
    }
}

/// The line that turns the IPC on. mpv lets only the same user use the pipe or the socket.
fn line() -> &'static str {
    match cfg!(windows) {
        true => r"input-ipc-server=\\.\pipe\teto-mpv",
        // In mpv's own folder, which other users cannot write to as they can `/tmp`.
        false => "input-ipc-server=~~/teto.sock",
    }
}

/// The text of a file with the line at its top, in the file's own line endings.
fn with_line(old: &[u8]) -> Vec<u8> {
    let (bom, text) = match old.strip_prefix(BOM) {
        Some(text) => (BOM, text),
        None => (&[][..], old),
    };
    let ending = match text.iter().position(|byte| *byte == b'\n') {
        Some(at) if at > 0 && text[at - 1] == b'\r' => "\r\n",
        Some(_) => "\n",
        None if cfg!(windows) => "\r\n",
        None => "\n",
    };
    let line = line();
    [
        bom,
        format!("{COMMENT}{ending}{line}{ending}").as_bytes(),
        text,
    ]
    .concat()
}

/// Writes beside the file, then takes its place, so that a crash leaves one or the other. Not
/// `data::atomic`: this folder is not ours, and the file keeps its permissions.
fn write(
    file: &Path,
    temporary: &Path,
    new: &[u8],
    before: Option<&[u8]>,
) -> Result<(), ConfError> {
    let mut output = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(temporary)?;
    output.write_all(new)?;
    output.sync_all()?;
    drop(output);
    if before.is_some() {
        let permissions = std::fs::metadata(file)?.permissions();
        if permissions.readonly() {
            return Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied).into());
        }
        std::fs::set_permissions(temporary, permissions)?;
    }
    if read(file)?.as_deref() != before {
        return Err(ConfError::Changed);
    }
    std::fs::rename(temporary, file)?;
    Ok(())
}

/// The bytes of a file, `None` when there is none.
fn read(file: &Path) -> Result<Option<Vec<u8>>, ConfError> {
    use std::io::Read as _;

    let opened = match std::fs::File::open(file) {
        Ok(opened) => opened,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    let mut bytes = Vec::new();
    opened.take(MAX_SIZE + 1).read_to_end(&mut bytes)?;
    match bytes.len() as u64 > MAX_SIZE {
        true => Err(ConfError::NotText),
        false => Ok(Some(bytes)),
    }
}

/// One time the option is written in a file.
#[derive(Debug, PartialEq, Eq)]
struct Written {
    value: String,
    in_profile: bool,
}

/// Every time the option is written, in order.
fn options(text: &[u8]) -> Vec<Written> {
    let text = String::from_utf8_lossy(text.strip_prefix(BOM).unwrap_or(text)).into_owned();
    let mut in_profile = false;
    let mut found = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if let Some(profile) = line.strip_prefix('[') {
            let name = profile.split(']').next().unwrap_or_default();
            in_profile = name != "default";
            continue;
        }
        let line = line.strip_prefix("--").unwrap_or(line);
        let end = line
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
            .unwrap_or(line.len());
        let (name, rest) = line.split_at(end);
        if name == OPTION || name == OLD_OPTION {
            let value = rest.trim_start().strip_prefix('=').unwrap_or_default();
            found.push(Written {
                value: value_of(value.trim_start()),
                in_profile,
            });
        }
    }
    found
}

/// The value of an option: in quotes, with its length before it (`%5%value`), or up to a
/// comment.
fn value_of(text: &str) -> String {
    for quote in ['"', '\''] {
        if let Some(quoted) = text.strip_prefix(quote) {
            return quoted.split(quote).next().unwrap_or_default().to_owned();
        }
    }
    if let Some((length, value)) = text.strip_prefix('%').and_then(|rest| rest.split_once('%'))
        && let Some(value) = length.parse().ok().and_then(|length| value.get(..length))
    {
        return value.to_owned();
    }
    text.split('#').next().unwrap_or_default().trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder of its own, removed at the end.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let folder =
                std::env::temp_dir().join(format!("teto-mpv-conf-{}-{name}", std::process::id()));
            std::fs::create_dir_all(&folder).expect("folder");
            Self(folder)
        }

        fn conf(&self) -> MpvConf {
            MpvConf {
                folders: vec![self.0.clone()],
            }
        }

        fn write(&self, bytes: &[u8]) {
            std::fs::write(self.0.join("mpv.conf"), bytes).expect("write");
        }

        fn read(&self) -> Vec<u8> {
            std::fs::read(self.0.join("mpv.conf")).expect("read")
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn the_line_goes_to_the_top_and_nothing_else_moves() {
        for (name, old, ending) in [
            ("lf", &b"vo=gpu\n\n[night]\nvolume=20\n"[..], "\n"),
            (
                "crlf",
                b"# caf\xC3\xA9\r\nvo=gpu\r\n[night]\r\nvolume=20",
                "\r\n",
            ),
            ("bom", b"\xEF\xBB\xBFvo=gpu\n", "\n"),
        ] {
            let folder = Folder::new(name);
            folder.write(old);
            let conf = folder.conf();
            let ConfStatus::Missing { file, line } = conf.status().expect("status") else {
                panic!("the option is missing");
            };
            assert_eq!(file, folder.0.join("mpv.conf"));
            assert_eq!(folder.read(), old, "asking changes nothing");
            conf.add_line().expect("added");
            let new = folder.read();
            let text = old.strip_prefix(BOM).unwrap_or(old);
            let added = format!("{COMMENT}{ending}{line}{ending}");
            assert!(new.ends_with(text));
            assert_eq!(new.len(), old.len() + added.len());
            assert_eq!(new.starts_with(BOM), old.starts_with(BOM));
            assert_eq!(conf.status().expect("status"), ConfStatus::On);
            assert!(matches!(conf.add_line(), Err(ConfError::AlreadySet)));
            assert_eq!(folder.read(), new, "a second time changes nothing");
            let left = std::fs::read_dir(&folder.0).expect("folder").count();
            assert_eq!(left, 1, "no temporary file is left");
        }
    }

    #[test]
    fn a_missing_file_is_made_with_its_folder() {
        let folder = Folder::new("missing");
        let conf = MpvConf {
            folders: vec![folder.0.join("mpv")],
        };
        assert!(matches!(conf.status(), Ok(ConfStatus::Missing { .. })));
        assert!(!folder.0.join("mpv").exists(), "asking creates nothing");
        conf.add_line().expect("added");
        assert_eq!(conf.status().expect("status"), ConfStatus::On);
        assert!(conf.address().is_some());
    }

    #[test]
    fn a_choice_of_the_user_is_never_changed() {
        for (name, text) in [
            ("profile", "[tools]\ninput-ipc-server=/tmp/mpv\n"),
            ("empty", "input-ipc-server=\n"),
            ("old", "input-unix-socket=\n"),
        ] {
            let folder = Folder::new(name);
            folder.write(text.as_bytes());
            let conf = folder.conf();
            assert!(matches!(conf.status(), Ok(ConfStatus::Set { .. })));
            assert_eq!(conf.address(), None, "{name}");
            assert!(matches!(conf.add_line(), Err(ConfError::AlreadySet)));
            assert_eq!(folder.read(), text.as_bytes());
        }
        let folder = Folder::new("utf16");
        let utf16 = b"\xFF\xFEv\0o\0=\0g\0p\0u\0";
        folder.write(utf16);
        assert!(matches!(folder.conf().add_line(), Err(ConfError::NotText)));
        assert_eq!(folder.read(), utf16);
    }

    #[test]
    fn the_option_is_read_as_mpv_reads_it() {
        let value = |text: &str| {
            options(text.as_bytes())
                .into_iter()
                .rfind(|option| !option.in_profile)
                .map(|option| option.value)
        };
        assert_eq!(value("input-ipc-server=a # why").as_deref(), Some("a"));
        assert_eq!(
            value("  --input-ipc-server = 'a b'").as_deref(),
            Some("a b")
        );
        assert_eq!(value("input-ipc-server=\"a#b\"").as_deref(), Some("a#b"));
        assert_eq!(value("input-ipc-server=%3%a#bc").as_deref(), Some("a#b"));
        assert_eq!(
            value("input-ipc-server=a\ninput-ipc-server=b").as_deref(),
            Some("b")
        );
        assert_eq!(value("# input-ipc-server=a"), None);
        assert_eq!(value("input-ipc-server-extra=a"), None);
        assert_eq!(value("[p]\ninput-ipc-server=a"), None);
        assert_eq!(
            value("[p]\nvo=x\n[default]\ninput-ipc-server=a").as_deref(),
            Some("a")
        );
    }

    #[test]
    fn the_folder_is_the_one_mpv_reads() {
        let folder = Folder::new("where");
        let program = folder.0.join("mpv.exe");
        let users = folder.0.join("user");
        let find = |flavor, home: Option<&str>| {
            let home = home.map(OsString::from);
            let users = users.clone();
            MpvConf::find(flavor, Some(&program), &move |name| match name {
                "MPV_HOME" | "MPVNET_HOME" => home.clone(),
                "APPDATA" | "XDG_CONFIG_HOME" | "HOME" => Some(users.clone().into()),
                _ => None,
            })
            .expect("a folder")
        };
        assert_eq!(find(Flavor::Mpv, None).folders[0], users.join("mpv"));
        assert_eq!(find(Flavor::Mpv, Some("else")).folders, [Path::new("else")]);
        if cfg!(windows) {
            assert_eq!(find(Flavor::MpvNet, None).folders, [users.join("mpv.net")]);
            let portable = folder.0.join("portable_config");
            std::fs::create_dir_all(&portable).expect("folder");
            assert_eq!(find(Flavor::Mpv, None).folders[0], portable);
            assert_eq!(find(Flavor::MpvNet, None).folders, [portable]);
            assert_eq!(find(Flavor::Mpv, Some("else")).folders, [Path::new("else")]);
        }
    }

    #[cfg(windows)]
    #[test]
    fn a_short_name_is_a_pipe() {
        let folder = Folder::new("pipe");
        folder.write(b"input-ipc-server=/tmp/mpv\n");
        assert_eq!(
            folder.conf().address().as_deref(),
            Some(r"\\.\pipe\/tmp/mpv")
        );
    }
}
