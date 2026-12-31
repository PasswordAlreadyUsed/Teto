//! An example of each list format, which the interface shows to whoever wants to write or prepare a
//! file to import.
//!
//! Each one is a whole file that [`crate::data::import`] reads, except the database one: the SQL
//! that turns it into one. These anime do not exist.

use crate::data::import::ImportFormat;

const CSV: &str = "\
title,status,progress,total,score,started_on,finished_on,rewatches,mal_id,anilist_id,notes
First Example,completed,12,12,85,2026-01-05,2026-03-23,1,100001,200001,\"Great ending, to watch again\"
Second Example,watching,4,24,,2026-04-02,,0,100002,,
Third Example,planned,,,,,,,,,
";

const JSON: &str = r#"{
  "format": "teto-watchlist",
  "version": 1,
  "entries": [
    {
      "title": "First Example",
      "status": "completed",
      "progress": 12,
      "total": 12,
      "score": 85,
      "started_on": "2026-01-05",
      "finished_on": "2026-03-23",
      "rewatches": 1,
      "notes": "Great ending, to watch again",
      "ids": { "mal": 100001, "anilist": 200001 }
    },
    { "title": "Third Example", "status": "planned" }
  ]
}
"#;

const ANILIST: &str = r#"{
  "data": {
    "MediaListCollection": {
      "user": { "mediaListOptions": { "scoreFormat": "POINT_100" } },
      "lists": [
        {
          "name": "Completed",
          "entries": [
            {
              "mediaId": 200001,
              "status": "COMPLETED",
              "progress": 12,
              "score": 85,
              "repeat": 1,
              "startedAt": { "year": 2026, "month": 1, "day": 5 },
              "completedAt": { "year": 2026, "month": 3, "day": 23 },
              "media": {
                "idMal": 100001,
                "episodes": 12,
                "title": { "romaji": "First Example" }
              }
            }
          ]
        }
      ]
    }
  }
}
"#;

const MY_ANIME_LIST: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<myanimelist>
  <anime>
    <series_animedb_id>100001</series_animedb_id>
    <series_title><![CDATA[First Example]]></series_title>
    <series_episodes>12</series_episodes>
    <my_watched_episodes>12</my_watched_episodes>
    <my_start_date>2026-01-05</my_start_date>
    <my_finish_date>2026-03-23</my_finish_date>
    <my_score>8</my_score>
    <my_status>Completed</my_status>
    <my_times_watched>1</my_times_watched>
    <update_on_import>1</update_on_import>
  </anime>
</myanimelist>
"#;

const SQLITE: &str = "\
PRAGMA user_version = 5;
CREATE TABLE entries (
  id INTEGER PRIMARY KEY,
  title TEXT NOT NULL,
  mal_id INTEGER,
  anilist_id INTEGER,
  anidb_id INTEGER,
  nautiljon_slug TEXT,
  status TEXT NOT NULL,
  progress INTEGER NOT NULL DEFAULT 0,
  total INTEGER,
  score INTEGER,
  started_on TEXT,
  finished_on TEXT,
  rewatches INTEGER NOT NULL DEFAULT 0,
  notes TEXT NOT NULL DEFAULT '',
  updated_at INTEGER NOT NULL DEFAULT 0,
  scored_at INTEGER NOT NULL DEFAULT 0
);
INSERT INTO entries (title, mal_id, status, progress, total, score)
VALUES ('First Example', 100001, 'completed', 12, 12, 85);
";

/// The formats that have an example, in the order the interface shows them.
pub const FORMATS: [ImportFormat; 5] = [
    ImportFormat::Csv,
    ImportFormat::Json,
    ImportFormat::MyAnimeList,
    ImportFormat::AniList,
    ImportFormat::Sqlite,
];

/// The example of `format`; empty for a site's list, which is not a file.
pub fn example(format: ImportFormat) -> &'static str {
    match format {
        ImportFormat::Csv => CSV,
        ImportFormat::Json => JSON,
        ImportFormat::MyAnimeList => MY_ANIME_LIST,
        ImportFormat::AniList => ANILIST,
        ImportFormat::Sqlite => SQLITE,
        ImportFormat::Nautiljon | ImportFormat::Account(_) => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::import::read;
    use crate::domain::watchlist::Status;

    #[test]
    fn every_example_is_a_file_that_is_read() {
        let folder = std::env::temp_dir().join(format!("teto-examples-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("folder");
        for (place, format) in FORMATS.into_iter().enumerate() {
            let path = folder.join(place.to_string());
            match format {
                ImportFormat::Sqlite => rusqlite::Connection::open(&path)
                    .and_then(|base| base.execute_batch(example(format)))
                    .expect("database"),
                _ => std::fs::write(&path, example(format)).expect("written"),
            }
            let parsed = read(&path).expect("read");
            assert_eq!((parsed.format, parsed.refused.len()), (format, 0));
            let first = &parsed.entries[0];
            assert_eq!(first.title, "First Example", "{format:?}");
            assert_eq!((first.status, first.progress), (Status::Completed, 12));
            assert_eq!((first.total, first.ids.mal), (Some(12), Some(100_001)));
            assert!(first.score.is_some_and(|score| score >= 80));
        }
        let _ = std::fs::remove_dir_all(&folder);
    }
}
