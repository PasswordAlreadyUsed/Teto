members-title = Members

# home page
home-detection = Detection
home-detection-empty = Nothing detected yet. Start an anime in Jellyfin, in a media player or on one of your tracking sites and it will show up here.
home-history = Watched since the app opened
home-watched-episode = Episode { $episode } · { $source }
home-watched-season = Season { $season }, episode { $episode } · { $source }
home-detection-heading = { $series } — season { $season }, episode { $episode }
home-detection-heading-movie = { $series }
home-detection-source = Source
home-detection-state = State
home-detection-state-unknown = page open, playback unknown
home-detection-state-silent = page open, no sound
home-detection-state-playing = playing
home-detection-state-paused = paused
home-detection-state-stopped = stopped
home-detection-kind = Type
home-detection-kind-episode = episode
home-detection-kind-movie = movie
home-detection-progress = Progress
home-detection-percent = { $percent } %
home-detection-counted = Counts as watched
home-detection-counted-yes = yes
home-detection-counted-no = not yet
home-detection-year = Year
home-detection-jellyfin-ids = Jellyfin IDs
home-detection-resolved = Resolved
home-detection-retained-ids = Retained IDs
home-detection-none = —
home-detection-site-mal = MAL
home-detection-site-anilist = AniList
home-detection-site-nautiljon = Nautiljon
home-detection-poster = { $site } poster for { $title }
home-detection-open = Open the { $site } page of { $title }
home-detection-correct = Manual correction
home-detection-fix-title = Correct the detection
home-detection-fix-detail = Pick the right anime or type its IDs. The correction is saved and applied to the next detections of this anime.
home-detection-fix-search = Search an anime
home-detection-fix-search-hint = Title of the right anime
home-detection-fix-no-results = No anime found for this title
home-detection-fix-choice = { $title } ({ $details })
home-detection-fix-episodes =
    { $count ->
        [one] 1 episode
       *[other] { $count } episodes
    }
home-detection-fix-mal = MyAnimeList ID
home-detection-fix-mal-hint = e.g. 41491
home-detection-fix-anilist = AniList ID
home-detection-fix-anilist-hint = e.g. 116752
home-detection-fix-anidb = AniDB ID
home-detection-fix-anidb-hint = e.g. 15459
home-detection-fix-nautiljon = Nautiljon page
home-detection-fix-nautiljon-hint = Page address or slug
home-detection-fix-nautiljon-note = Left empty, the page is searched from the anime's titles.
home-detection-fix-invalid = IDs are numbers only.
home-detection-fix-empty = Pick an anime, or enter at least one ID or a Nautiljon page.
home-detection-fix-save = Save correction
home-recently-added = Recently added

# quick search
powerbar-title = Quick search
powerbar-open = Open

# search page
search-placeholder = Which anime are you looking for?
search-submit = Search
search-hint = Type a title to find an anime of your list, or to add a new one.
search-running = Searching…
search-list-only = Nothing in your list. The anime database is not ready yet.
search-listed = In your list
search-known = Not in your list
search-add = Add
search-no-matches = No anime found
search-results = Results

# player bar
player-position = Position

# the anime list kept on this computer
watchlist-empty = Your list is empty. Add an anime, or watch one: it is added once an episode counts as watched.
watchlist-not-loaded = Your list could not be loaded.
watchlist-add = Add an anime
watchlist-add-title = Add an anime
watchlist-edit = Edit
watchlist-edit-title = Edit anime
watchlist-remove = Remove from my list
watchlist-remove-title = Remove from my list
watchlist-remove-detail = Remove “{ $name }” from your list? Its episodes, score and dates are lost here. The entry on your services stays.
watchlist-remove-detail-services = Remove “{ $name }” from your list? Its episodes, score and dates are lost here. Your services keep it, unless you tick them.
watchlist-remove-from = Remove it from { $service } too
watchlist-remove-from-note = On a service this is permanent: its episodes, score, dates and notes there are deleted, and the app cannot bring them back.
watchlist-remove-confirm = Remove
watchlist-next = Mark one more episode as seen
watchlist-voices = Show the voice actors
home-anime = My anime
home-anime-empty = Your list has no anime yet
anime-last-viewed = Last watched on { $date }
anime-not-viewed = Not watched yet
resume-episode = Play episode { $episode } ({ $source })
resume-film = Resume the film ({ $source })
anime-studio = Studio
anime-tag = Genre
anime-sort-viewed = Last watched
anime-sort-title = Title
anime-sort-progress = Progress
anime-sort-score = Score
anime-sort-count = Number of anime
anime-open-on = Open on { $site }
anime-reading = Reading your list…
anime-none-watched = The anime you watch will show here
anime-no-details = The anime database says nothing here about the anime of your list
voices-title = Voice actors
voices-row = { $name }, { $characters }
voices-idle = Watch an anime to see its voice actors
voices-language = Language of the voices
voices-original = { $language } (original)
voices-missing = No voice actor is known in the language you watch ({ $language }). These are the original ones.
voices-none = No voice actor is known in this language for this anime
voices-failed = AniList did not answer
voices-source = See its page on { $site }
voices-more = More
watchlist-row = { $title }, { $status }, { $progress }
watchlist-status = Status
watchlist-status-all = All
watchlist-status-watching = Watching
watchlist-status-rewatching = Rewatching
watchlist-status-completed = Completed
watchlist-status-on-hold = On hold
watchlist-status-dropped = Dropped
watchlist-status-planned = Planned
watchlist-title-hint = Title of the anime
watchlist-title-wrong = Give the anime a title
watchlist-nameless = Give a title, a MyAnimeList or AniList ID, or a Nautiljon page
watchlist-untitled = This anime was not recognized. Give its title to add it anyway
watchlist-two-anime = These two IDs are of different anime
watchlist-id-wrong = Write its number, or paste the address of its page on this service
watchlist-mal-hint = Number or page address
watchlist-anilist-hint = Number or page address
watchlist-progress = Episodes seen
watchlist-progress-hint = 0
watchlist-progress-wrong = More than the anime has
watchlist-total = Episodes
watchlist-total-hint = Unknown
watchlist-score = Score
watchlist-score-hint = Out of 10
watchlist-score-wrong = A score goes from 0.1 to 10
watchlist-started = Started
watchlist-added-on = Added on
watchlist-begun = Start
watchlist-finished = Finished
watchlist-date-hint = YYYY-MM-DD
watchlist-date-wrong = Write the date as YYYY-MM-DD
watchlist-dates-wrong = The end comes before the start
watchlist-number-wrong = Write a whole number
watchlist-notes = Notes
watchlist-notes-hint = Anything you want to remember
watchlist-page-hint = Page address or slug
watchlist-page-wrong = Paste the address of the anime's page on Nautiljon, or its slug (some+anime).
watchlist-notes-wrong = The notes are too long
watchlist-duplicate = { $title } is already in your list with one of these IDs
watchlist-export = Export my list
watchlist-format-csv = CSV (spreadsheet)
watchlist-format-json = JSON
watchlist-format-sqlite = SQLite database
watchlist-format-mal = XML (MyAnimeList)
watchlist-format-anilist = AniList list
watchlist-import = Import
watchlist-formats-open = File formats, with examples
watchlist-formats-title = File formats
watchlist-formats-detail = An example of each file Teto reads. Status: watching, rewatching, completed, on_hold, dropped or planned. Dates: YYYY-MM-DD. Score: from 1 to 100.
watchlist-formats-csv = Teto's export for spreadsheets. The first line names the columns, in any order. Only “title” and “status” are required.
watchlist-formats-json = Teto's own export. Only “title” and “status” are required for each anime.
watchlist-formats-mal = The file MyAnimeList exports and imports, .xml or .xml.gz. Its statuses are Watching, Completed, On-Hold, Dropped and Plan to Watch, and its scores go from 1 to 10. Exported by Teto, it leaves out the other services' IDs, and MyAnimeList only recognizes the anime that have a MyAnimeList ID.
watchlist-formats-anilist = What AniList's API answers to a MediaListCollection query. Teto reads it and does not write it.
watchlist-formats-sqlite = Teto's export as a database (.db). It is not a text file: this SQL makes one.
watchlist-formats-copy = Copy the example
watchlist-import-title = Import a list
watchlist-import-detail = { $format } · { $count ->
    [one] { $count } anime in the file
   *[other] { $count } anime in the file
}
watchlist-import-reading = Reading the file…
watchlist-import-writing = Importing…
watchlist-import-counts = New: { $new } · Different: { $differ } · Already there: { $same } · Unreadable: { $refused }
watchlist-import-differ = Different from your list ({ $count })
watchlist-import-differ-note = Your entries are kept unless you tick them.
watchlist-import-replace = Replace { $title }
watchlist-import-replace-all = Replace all
watchlist-import-keep-all = Keep all mine
watchlist-import-mine = Your list: { $values }
watchlist-import-theirs = The file: { $values }
watchlist-import-new = New ({ $count })
watchlist-import-refused = Unreadable ({ $count })
watchlist-import-failures = Not imported ({ $count })
watchlist-import-apply = { $count ->
    [0] Nothing to import
    [one] Import { $count } anime
   *[other] Import { $count } anime
}
watchlist-import-done = Added: { $added } · Replaced: { $replaced } · Left as they were: { $skipped } · Failed: { $failed }
watchlist-import-failed = Nothing was imported: { $reason }
watchlist-import-file = The file could not be read: { $reason }
watchlist-import-large = The file is too large
watchlist-import-unknown = This isn't a list Teto can read. It reads its own exports, MyAnimeList's XML and an AniList API answer.
watchlist-import-broken = This { $format } file is damaged: { $reason }
watchlist-import-new-version = This file comes from a newer version of Teto
watchlist-import-manga = This is a manga list
watchlist-import-status = Unknown status: { $status }
watchlist-import-value = Unreadable value: { $column }

# the rows a report leaves out
report-more = { $count ->
    [one] and { $count } more
   *[other] and { $count } more
}

# the report of a sync
sync-title = Last sync
sync-title-uploads = Sent to your services
sync-detail = Your lists were read into this computer's. Nothing was sent to the services.
sync-detail-ahead = Your lists were read into this computer's, which has more than they do. That is sent only if you choose to.
sync-detail-sent = Your lists were read into this computer's. What was sent to the services is listed here.
sync-detail-uploads = What this computer sent to your lists since it was opened, and what it could not.
sync-detail-one = What was read from this service and sent to it since Teto was opened.
sync-detail-one-ahead = Your list has more than this service does. That is sent only if you choose to.
sync-nothing-sent = Nothing was sent.
sync-send = { $count ->
    [one] Send { $count } anime
   *[other] Send { $count } anime
}
sync-ahead = To send to { $service } ({ $count })
sync-ahead-new = Will be added: { $stand }
sync-ahead-gone = Removed there. Would be added again: { $stand }
sync-sent = Sent ({ $count })
sync-queued = Waiting ({ $count })
sync-aside = Left as it is there ({ $count })
sync-aside-kept = Different there, and not replaced: { $fields }. Change it on its site.
sync-aside-no-place = This site only takes an anime from its first episode on.
sync-aside-unnamed = Nothing says which anime it is there. Add its id or address in its entry of My list.
sync-unsent = Not sent ({ $count })
sync-removal-waiting = To be removed there.
sync-removal-stopped = Was not removed there. { $reason } You can also remove it on its site.
sync-waiting = { $count ->
    [one] { $count } anime waits to be sent
   *[other] { $count } anime wait to be sent
}
sync-paused-user = You paused it. Nothing is sent until you resume.
sync-paused = Paused: { $reason } Nothing is sent until you resume.
sync-sending = Sending { $title }
sync-hold-pace = { $count ->
    [one] The next one leaves in about a minute: this site is left alone between two anime.
   *[other] The next one leaves in about { $count } minutes: this site is left alone between two anime.
}
sync-hold-hourly = { $count ->
    [one] The next one leaves in about a minute: enough anime were sent to this site for one hour.
   *[other] The next one leaves in about { $count } minutes: enough anime were sent to this site for one hour.
}
sync-hold-retry = { $count ->
    [one] It is tried again in about a minute.
   *[other] It is tried again in about { $count } minutes.
}
sync-hold-base = Waiting for the offline anime database, which tells one anime from another.
sync-left-moment = About a minute left
sync-left-minutes = { $count ->
    [one] About { $count } minute left
   *[other] About { $count } minutes left
}
sync-left-hours = { $count ->
    [one] About { $count } hour left
   *[other] About { $count } hours left
}
sync-pause = Pause
sync-resume = Resume
sync-clear = Clear
sync-skip = Skip
sync-skip-detail = Leaves { $title } out and goes on with the others
sync-control = { $action }: { $service }
sync-skipped-paused = Not read, since this service is paused.
sync-skipped-recent = Read a few minutes ago. This site is not asked again so soon.
sync-unrecognized = Not recognized ({ $count })
sync-unrecognized-hint = Nothing says for sure which anime these pages are, so they were left alone. To link one, give the address of its page in its entry of My list.
sync-problem-length = Your list counts { $here } episodes and this service { $there }. Check that it is the same anime.
sync-problem-refused = The service refused it (HTTP { $code }).
sync-problem-differs = The service answered something else than what was sent: { $fields }. Check it on its site.
upload-problem-sign-in = Sign in again in Settings, Anime tracking services.
upload-problem-refused = The service refused it.
upload-problem-unmatched = Nothing says for sure which anime it is on this service.
upload-problem-unknown = The service does not know this anime.
upload-problem-busy = The service asked for fewer requests.
upload-problem-down = The service does not answer as it should. Try again later.
upload-problem-offline = There is no connection to the service.
upload-problem-length = Your list and the service do not count the same number of episodes.
upload-problem-other-anime = The ids of this entry belong to two different anime. Correct them in My list.
upload-problem-differs = The service did not keep what was sent. Check it on its site.
upload-problem-challenge = The site asks to prove that you are not a robot. Open it in your browser before you resume.
upload-problem-unidentified = Its page is not known for sure. Give the address of its page in its entry of My list, then try again.
upload-problem-partial = The site shows only a part of this list, too long to be read whole.
upload-problem-stale = Something changed there at the same time.
upload-problem-elsewhere = It is in another of your lists there, such as the one of what to watch. Move it on the site.
upload-problem-skipped = You skipped it. It will be sent again when it next changes.
sync-read = { $count ->
    [one] { $count } anime read
   *[other] { $count } anime read
}
sync-read-same = { $count ->
    [one] { $count } anime read, nothing to change
   *[other] { $count } anime read, nothing to change
}
sync-failed = This list could not be read: { $reason }
sync-added = Added ({ $count })
sync-updated = Updated ({ $count })
sync-kept = Different there, kept as here ({ $count })
sync-refused = Not taken ({ $count })
sync-left-out = { $count ->
    [one] { $count } anime you removed here was left out
   *[other] { $count } anime you removed here were left out
}
sync-dates = Dates
sync-rewatches = Rewatches
