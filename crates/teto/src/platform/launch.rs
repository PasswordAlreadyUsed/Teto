//! Opens an episode again where it was watched: a page in the browser it was in, or a video in
//! the media player that had it.

use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::domain::file_name::{MediaKind, media_kind, read_path};
use crate::domain::title::normalize_title;

/// Whether that program can be started with a video. An application of the Windows Store cannot
/// be started by its path, and Kodi takes no file from outside once it runs.
pub fn takes_a_video(program: &Path) -> bool {
    let store = program
        .components()
        .any(|part| part.as_os_str().eq_ignore_ascii_case("WindowsApps"));
    let name = program.file_stem().unwrap_or_default().to_string_lossy();
    !store && !name.eq_ignore_ascii_case("kodi") && program.is_file()
}

/// Opens `address` in the browser of that name, else in the default one.
pub fn open_page(browser: &str, address: &str) -> io::Result<()> {
    // With its scheme, it is never an option for the program that gets it.
    let address = match address.contains("://") {
        true => address.to_owned(),
        false => format!("https://{address}"),
    };
    #[cfg(target_os = "windows")]
    if let Some(program) = crate::platform::browsers::program_of(browser)
        && ["http://", "https://"]
            .iter()
            .any(|scheme| address.starts_with(scheme))
    {
        let mut command = Command::new(program);
        // A throwaway browser has a profile of its own, which only the test knows.
        #[cfg(debug_assertions)]
        if let Ok(option) = std::env::var("TETO_BROWSER_OPTION") {
            command.arg(option);
        }
        return command.arg(&address).spawn().map(|_| ());
    }
    #[cfg(not(target_os = "windows"))]
    let _ = browser;
    crate::platform::browser::open_url(&address)
}

/// Plays `video`, a file or an address, `position` seconds in when the player can be told so.
pub fn play(program: &Path, video: &str, position: u64) -> io::Result<()> {
    let mut command = Command::new(program);
    command.args(arguments(program, video, position));
    if let Some(folder) = program.parent() {
        command.current_dir(folder);
    }
    command.spawn().map(|_| ())
}

/// What a player is started with. A video never begins with a dash: it is a whole path or an
/// address.
fn arguments(program: &Path, video: &str, position: u64) -> Vec<String> {
    let name = program.file_stem().unwrap_or_default().to_string_lossy();
    let name = name.to_lowercase();
    let video = video.to_owned();
    if position == 0 {
        return vec![video];
    }
    if name.contains("mpv") {
        return vec![format!("--start={position}"), video];
    }
    if name.contains("vlc") {
        return vec![format!("--start-time={position}"), video];
    }
    if name.starts_with("mpc-") {
        return vec![video, "/start".to_owned(), (position * 1000).to_string()];
    }
    if name.starts_with("potplayer") {
        return vec![video, format!("/seek={position}")];
    }
    vec![video]
}

/// The file `by` episodes after that one in its folder: of the same series and season, by their
/// names alone. `None` when there is none, or several.
pub fn beside(path: &Path, by: i64) -> Option<PathBuf> {
    if by == 0 {
        return path.is_file().then(|| path.to_owned());
    }
    let own = read_path(path).ok()?;
    let wanted = u32::try_from(i64::from(own.episode?) + by).ok()?;
    let title = normalize_title(&own.title);
    let files = std::fs::read_dir(path.parent()?).ok()?;
    let mut found = files.flatten().map(|file| file.path()).filter(|file| {
        // Its subtitles have the same name.
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        let video = media_kind(&name) == Some(MediaKind::Video);
        video
            && read_path(file).is_ok_and(|other| {
                other.episode == Some(wanted)
                    && other.season == own.season
                    && normalize_title(&other.title) == title
            })
    });
    let next = found.next()?;
    found.next().is_none().then_some(next)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_player_is_told_where_to_start_in_its_own_way() {
        let of = |program: &str, position| arguments(Path::new(program), "/v/a.mkv", position);
        assert_eq!(of("/bin/mpv.exe", 90), ["--start=90", "/v/a.mkv"]);
        assert_eq!(of("/bin/vlc", 90), ["--start-time=90", "/v/a.mkv"]);
        assert_eq!(of("/bin/mpc-hc64.exe", 90), ["/v/a.mkv", "/start", "90000"]);
        assert_eq!(of("/bin/other.exe", 90), ["/v/a.mkv"]);
        assert_eq!(of("/bin/mpv.exe", 0), ["/v/a.mkv"]);
        assert!(!takes_a_video(Path::new("/nowhere/mpv.exe")));
    }

    #[test]
    fn the_next_file_is_the_one_of_the_same_season() {
        let folder = std::env::temp_dir().join(format!("teto-resume-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).expect("a folder");
        for name in [
            "Some Show S01E05.mkv",
            "Some Show S01E06.mkv",
            "Some Show S02E06.mkv",
            "Another Show S01E06.mkv",
            "Some Show S01E06.srt",
            "Some Show S01E07.mkv",
            "Some Show S01E07 (1080p).mkv",
        ] {
            std::fs::write(folder.join(name), "").expect("a file");
        }
        let five = folder.join("Some Show S01E05.mkv");
        let of = |by| {
            let found = beside(&five, by)?;
            Some(found.file_name()?.to_string_lossy().into_owned())
        };
        assert_eq!(of(0).as_deref(), Some("Some Show S01E05.mkv"));
        assert_eq!(of(1).as_deref(), Some("Some Show S01E06.mkv"));
        assert_eq!(of(2), None, "nothing says which of the two");
        assert_eq!(of(3), None);
        assert_eq!(beside(&folder.join("Gone S01E01.mkv"), 0), None);
        let _ = std::fs::remove_dir_all(&folder);
    }
}
