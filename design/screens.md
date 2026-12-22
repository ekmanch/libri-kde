# Screens

The screenshot tour's checklist: every screen and state of Libri desktop as the
real app draws it, captured from the window at full resolution. Written by the
tour itself (`src/tour`); do not edit it by hand.

```fish
LIBRI_SHOT_TOUR=1 cargo run                    # the dark captures (the theme in use)
LIBRI_SHOT_TOUR=1 LIBRI_THEME=light cargo run  # the light captures
LIBRI_SHOT_TOUR=1 LIBRI_SHOT=plans cargo run   # only the states whose area or name contains it
```

The tour reads the real library and works on a copy of it in memory, so nothing
is committed, pushed or written to the library, `settings.json` or the cache.
The captures are in `design/screenshots/` (git-ignored). A ticked line was
captured; an unticked one says why not.

| Area | States | Dark | Light |
|---|---|---|---|
| splash | 2 | 2 | 2 |
| setup | 11 | 11 | 11 |
| home | 13 | 13 | 13 |
| library | 36 | 36 | 36 |
| details | 29 | 27 | 27 |
| covers | 16 | 16 | 16 |
| add | 34 | 29 | 29 |
| edit | 26 | 22 | 22 |
| dialogs | 23 | 23 | 23 |
| menus | 16 | 16 | 16 |
| coming-soon | 12 | 12 | 12 |
| plans | 30 | 26 | 26 |
| tags | 6 | 6 | 6 |
| settings | 34 | 34 | 34 |
| sync | 10 | 10 | 10 |
| empty | 9 | 9 | 9 |
| **All** | **307** | **292** | **292** |

## splash

- [x] `design/screenshots/splash/splash-dark.png` · splash · The splash while the library loads
- [x] `design/screenshots/splash/splash-light.png` · splash · The splash while the library loads
- [x] `design/screenshots/splash/splash-first-run-dark.png` · splash · The splash on a first run, with no repository yet
- [x] `design/screenshots/splash/splash-first-run-light.png` · splash · The splash on a first run, with no repository yet

## setup

- [x] `design/screenshots/setup/welcome-dark.png` · setup · Setup: the welcome step
- [x] `design/screenshots/setup/welcome-light.png` · setup · Setup: the welcome step
- [x] `design/screenshots/setup/connect-dark.png` · setup · Setup: the repository and the token
- [x] `design/screenshots/setup/connect-light.png` · setup · Setup: the repository and the token
- [x] `design/screenshots/setup/connect-checking-dark.png` · setup · Setup: Connect while GitHub is asked
- [x] `design/screenshots/setup/connect-checking-light.png` · setup · Setup: Connect while GitHub is asked
- [x] `design/screenshots/setup/connect-refused-dark.png` · setup · Setup: Connect after GitHub refused the token
- [x] `design/screenshots/setup/connect-refused-light.png` · setup · Setup: Connect after GitHub refused the token
- [x] `design/screenshots/setup/branch-dark.png` · setup · Setup: pick a branch
- [x] `design/screenshots/setup/branch-light.png` · setup · Setup: pick a branch
- [x] `design/screenshots/setup/file-dark.png` · setup · Setup: a new file or an existing one
- [x] `design/screenshots/setup/file-light.png` · setup · Setup: a new file or an existing one
- [x] `design/screenshots/setup/create-dark.png` · setup · Setup: create a new library file
- [x] `design/screenshots/setup/create-light.png` · setup · Setup: create a new library file
- [x] `design/screenshots/setup/create-creating-dark.png` · setup · Setup: Create while the file is pushed
- [x] `design/screenshots/setup/create-creating-light.png` · setup · Setup: Create while the file is pushed
- [x] `design/screenshots/setup/existing-dark.png` · setup · Setup: pick an existing library file
- [x] `design/screenshots/setup/existing-light.png` · setup · Setup: pick an existing library file
- [x] `design/screenshots/setup/which-library-dark.png` · setup · Setup: which library to keep, this computer's or GitHub's
- [x] `design/screenshots/setup/which-library-light.png` · setup · Setup: which library to keep, this computer's or GitHub's
- [x] `design/screenshots/setup/done-dark.png` · setup · Setup: connected
- [x] `design/screenshots/setup/done-light.png` · setup · Setup: connected

## home

- [x] `design/screenshots/home/home-grid-dark.png` · home · Home in the grid view: the shelves, the active plan and Recently added
- [x] `design/screenshots/home/home-grid-light.png` · home · Home in the grid view: the shelves, the active plan and Recently added
- [x] `design/screenshots/home/home-list-dark.png` · home · Home in the list view: the shelves, the active plan and Recently added
- [x] `design/screenshots/home/home-list-light.png` · home · Home in the list view: the shelves, the active plan and Recently added
- [x] `design/screenshots/home/home-text-dark.png` · home · Home in the text view: the shelves, the active plan and Recently added
- [x] `design/screenshots/home/home-text-light.png` · home · Home in the text view: the shelves, the active plan and Recently added
- [x] `design/screenshots/home/home-selected-dark.png` · home · Home with a title selected: its details in the side column
- [x] `design/screenshots/home/home-selected-light.png` · home · Home with a title selected: its details in the side column
- [x] `design/screenshots/home/home-list-selected-dark.png` · home · Home in the list view with a title selected
- [x] `design/screenshots/home/home-list-selected-light.png` · home · Home in the list view with a title selected
- [x] `design/screenshots/home/home-no-plan-dark.png` · home · Home with no active plan (the plans removed in memory)
- [x] `design/screenshots/home/home-no-plan-light.png` · home · Home with no active plan (the plans removed in memory)
- [x] `design/screenshots/home/just-released-dark.png` · home · Home's Just released with six titles and See all
- [x] `design/screenshots/home/just-released-light.png` · home · Home's Just released with six titles and See all
- [x] `design/screenshots/home/just-released-3-dark.png` · home · Home's Just released with three titles and Dismiss all
- [x] `design/screenshots/home/just-released-3-light.png` · home · Home's Just released with three titles and Dismiss all
- [x] `design/screenshots/home/just-released-all-dark.png` · home · Home's Just released drilled in: the whole list
- [x] `design/screenshots/home/just-released-all-light.png` · home · Home's Just released drilled in: the whole list
- [x] `design/screenshots/home/just-released-list-dark.png` · home · Home's Just released in the list view
- [x] `design/screenshots/home/just-released-list-light.png` · home · Home's Just released in the list view
- [x] `design/screenshots/home/see-all-recently-added-dark.png` · home · Home's Recently added shelf opened with See all
- [x] `design/screenshots/home/see-all-recently-added-light.png` · home · Home's Recently added shelf opened with See all
- [x] `design/screenshots/home/see-all-top-rated-dark.png` · home · Home's Top rated shelf opened with See all
- [x] `design/screenshots/home/see-all-top-rated-light.png` · home · Home's Top rated shelf opened with See all
- [x] `design/screenshots/home/see-all-in-progress-dark.png` · home · Home's In progress shelf opened with See all
- [x] `design/screenshots/home/see-all-in-progress-light.png` · home · Home's In progress shelf opened with See all

## library

- [x] `design/screenshots/library/movies-grid-dark.png` · library · Movies in the grid view
- [x] `design/screenshots/library/movies-grid-light.png` · library · Movies in the grid view
- [x] `design/screenshots/library/movies-list-dark.png` · library · Movies in the list view
- [x] `design/screenshots/library/movies-list-light.png` · library · Movies in the list view
- [x] `design/screenshots/library/movies-text-dark.png` · library · Movies in the text view
- [x] `design/screenshots/library/movies-text-light.png` · library · Movies in the text view
- [x] `design/screenshots/library/shows-grid-dark.png` · library · Shows in the grid view
- [x] `design/screenshots/library/shows-grid-light.png` · library · Shows in the grid view
- [x] `design/screenshots/library/shows-list-dark.png` · library · Shows in the list view
- [x] `design/screenshots/library/shows-list-light.png` · library · Shows in the list view
- [x] `design/screenshots/library/shows-text-dark.png` · library · Shows in the text view
- [x] `design/screenshots/library/shows-text-light.png` · library · Shows in the text view
- [x] `design/screenshots/library/books-grid-dark.png` · library · Books in the grid view
- [x] `design/screenshots/library/books-grid-light.png` · library · Books in the grid view
- [x] `design/screenshots/library/books-list-dark.png` · library · Books in the list view
- [x] `design/screenshots/library/books-list-light.png` · library · Books in the list view
- [x] `design/screenshots/library/books-text-dark.png` · library · Books in the text view
- [x] `design/screenshots/library/books-text-light.png` · library · Books in the text view
- [x] `design/screenshots/library/games-grid-dark.png` · library · Games in the grid view
- [x] `design/screenshots/library/games-grid-light.png` · library · Games in the grid view
- [x] `design/screenshots/library/games-list-dark.png` · library · Games in the list view
- [x] `design/screenshots/library/games-list-light.png` · library · Games in the list view
- [x] `design/screenshots/library/games-text-dark.png` · library · Games in the text view
- [x] `design/screenshots/library/games-text-light.png` · library · Games in the text view
- [x] `design/screenshots/library/music-grid-dark.png` · library · Music, the Artists tab, in the grid view
- [x] `design/screenshots/library/music-grid-light.png` · library · Music, the Artists tab, in the grid view
- [x] `design/screenshots/library/music-list-dark.png` · library · Music, the Artists tab, in the list view
- [x] `design/screenshots/library/music-list-light.png` · library · Music, the Artists tab, in the list view
- [x] `design/screenshots/library/music-text-dark.png` · library · Music, the Artists tab, in the text view
- [x] `design/screenshots/library/music-text-light.png` · library · Music, the Artists tab, in the text view
- [x] `design/screenshots/library/anime-grid-dark.png` · library · Anime in the grid view
- [x] `design/screenshots/library/anime-grid-light.png` · library · Anime in the grid view
- [x] `design/screenshots/library/anime-list-dark.png` · library · Anime in the list view
- [x] `design/screenshots/library/anime-list-light.png` · library · Anime in the list view
- [x] `design/screenshots/library/anime-text-dark.png` · library · Anime in the text view
- [x] `design/screenshots/library/anime-text-light.png` · library · Anime in the text view
- [x] `design/screenshots/library/music-albums-grid-dark.png` · library · Music, the albums tab, in the grid view
- [x] `design/screenshots/library/music-albums-grid-light.png` · library · Music, the albums tab, in the grid view
- [x] `design/screenshots/library/music-albums-list-dark.png` · library · Music, the albums tab, in the list view
- [x] `design/screenshots/library/music-albums-list-light.png` · library · Music, the albums tab, in the list view
- [x] `design/screenshots/library/music-albums-text-dark.png` · library · Music, the albums tab, in the text view
- [x] `design/screenshots/library/music-albums-text-light.png` · library · Music, the albums tab, in the text view
- [x] `design/screenshots/library/music-songs-grid-dark.png` · library · Music, the songs tab, in the grid view
- [x] `design/screenshots/library/music-songs-grid-light.png` · library · Music, the songs tab, in the grid view
- [x] `design/screenshots/library/music-songs-list-dark.png` · library · Music, the songs tab, in the list view
- [x] `design/screenshots/library/music-songs-list-light.png` · library · Music, the songs tab, in the list view
- [x] `design/screenshots/library/music-songs-text-dark.png` · library · Music, the songs tab, in the text view
- [x] `design/screenshots/library/music-songs-text-light.png` · library · Music, the songs tab, in the text view
- [x] `design/screenshots/library/music-artist-dark.png` · library · An artist's page: their albums and songs
- [x] `design/screenshots/library/music-artist-light.png` · library · An artist's page: their albums and songs
- [x] `design/screenshots/library/several-types-dark.png` · library · Movies and Shows together, grouped by type
- [x] `design/screenshots/library/several-types-light.png` · library · Movies and Shows together, grouped by type
- [x] `design/screenshots/library/panel-unpinned-dark.png` · library · A list with the details panel unpinned: the list at full width
- [x] `design/screenshots/library/panel-unpinned-light.png` · library · A list with the details panel unpinned: the list at full width
- [x] `design/screenshots/library/panel-drawer-dark.png` · library · The details as a drawer over the grid, the panel unpinned
- [x] `design/screenshots/library/panel-drawer-light.png` · library · The details as a drawer over the grid, the panel unpinned
- [x] `design/screenshots/library/sorted-by-title-dark.png` · library · Movies in the grid by title, with the section rail's letters
- [x] `design/screenshots/library/sorted-by-title-light.png` · library · Movies in the grid by title, with the section rail's letters
- [x] `design/screenshots/library/sorted-by-year-dark.png` · library · Movies in the list by year, with the section rail's decades
- [x] `design/screenshots/library/sorted-by-year-light.png` · library · Movies in the list by year, with the section rail's decades
- [x] `design/screenshots/library/status-want-dark.png` · library · Movies with the Want status chip picked
- [x] `design/screenshots/library/status-want-light.png` · library · Movies with the Want status chip picked
- [x] `design/screenshots/library/search-dark.png` · library · A search across everything, with the tags it names as chips
- [x] `design/screenshots/library/search-light.png` · library · A search across everything, with the tags it names as chips
- [x] `design/screenshots/library/search-music-dark.png` · library · A search under Music's Songs tab
- [x] `design/screenshots/library/search-music-light.png` · library · A search under Music's Songs tab
- [x] `design/screenshots/library/search-nothing-dark.png` · library · A search that finds nothing
- [x] `design/screenshots/library/search-nothing-light.png` · library · A search that finds nothing
- [x] `design/screenshots/library/filtered-by-tag-dark.png` · library · Movies filtered by a tag
- [x] `design/screenshots/library/filtered-by-tag-light.png` · library · Movies filtered by a tag
- [x] `design/screenshots/library/filtered-by-director-dark.png` · library · Movies filtered by a director's tag
- [x] `design/screenshots/library/filtered-by-director-light.png` · library · Movies filtered by a director's tag

## details

- [x] `design/screenshots/details/movie-dark.png` · details · The details of a movie, beside its list
- [x] `design/screenshots/details/movie-light.png` · details · The details of a movie, beside its list
- [x] `design/screenshots/details/show-dark.png` · details · The details of a show, beside its list
- [x] `design/screenshots/details/show-light.png` · details · The details of a show, beside its list
- [x] `design/screenshots/details/book-dark.png` · details · The details of a book, beside its list
- [x] `design/screenshots/details/book-light.png` · details · The details of a book, beside its list
- [x] `design/screenshots/details/game-dark.png` · details · The details of a game, beside its list
- [x] `design/screenshots/details/game-light.png` · details · The details of a game, beside its list
- [x] `design/screenshots/details/album-dark.png` · details · The details of an album, beside its list
- [x] `design/screenshots/details/album-light.png` · details · The details of an album, beside its list
- [x] `design/screenshots/details/song-dark.png` · details · The details of a song, beside its list
- [x] `design/screenshots/details/song-light.png` · details · The details of a song, beside its list
- [x] `design/screenshots/details/anime-dark.png` · details · The details of an anime, beside its list
- [x] `design/screenshots/details/anime-light.png` · details · The details of an anime, beside its list
- [x] `design/screenshots/details/status-menu-dark.png` · details · The details' status menu under its pill
- [x] `design/screenshots/details/status-menu-light.png` · details · The details' status menu under its pill
- [x] `design/screenshots/details/tags-popover-dark.png` · details · The details' popover with every tag
- [x] `design/screenshots/details/tags-popover-light.png` · details · The details' popover with every tag
- [x] `design/screenshots/details/about-popover-dark.png` · details · The details' popover with the whole About text
- [x] `design/screenshots/details/about-popover-light.png` · details · The details' popover with the whole About text
- [x] `design/screenshots/details/note-popover-dark.png` · details · The details' note editor
- [x] `design/screenshots/details/note-popover-light.png` · details · The details' note editor
- [x] `design/screenshots/details/rating-picker-dark.png` · details · The details' rating picker
- [x] `design/screenshots/details/rating-picker-light.png` · details · The details' rating picker
- [x] `design/screenshots/details/tag-picker-dark.png` · details · The details' + Tag picker over the library
- [x] `design/screenshots/details/tag-picker-light.png` · details · The details' + Tag picker over the library
- [x] `design/screenshots/details/track-rating-dark.png` · details · An album's track list with a track's rating picker open
- [x] `design/screenshots/details/track-rating-light.png` · details · An album's track list with a track's rating picker open
- [x] `design/screenshots/details/tracks-failed-dark.png` · details · An album whose track list could not be loaded, with Retry
- [x] `design/screenshots/details/tracks-failed-light.png` · details · An album whose track list could not be loaded, with Retry
- [x] `design/screenshots/details/tracks-unmatched-dark.png` · details · An album with no online match: its tracks are added by hand
- [x] `design/screenshots/details/tracks-unmatched-light.png` · details · An album with no online match: its tracks are added by hand
- [ ] `design/screenshots/details/match-card-dark.png` · details · An album with a possible online match: the card in its details **Not captured:** not run yet.
- [ ] `design/screenshots/details/match-card-light.png` · details · An album with a possible online match: the card in its details **Not captured:** not run yet.
- [ ] `design/screenshots/details/match-review-dark.png` · details · The Review dialog: an album beside its possible online match **Not captured:** not run yet.
- [ ] `design/screenshots/details/match-review-light.png` · details · The Review dialog: an album beside its possible online match **Not captured:** not run yet.
- [x] `design/screenshots/details/season-menu-dark.png` · details · A season's status menu in a show's details
- [x] `design/screenshots/details/season-menu-light.png` · details · A season's status menu in a show's details
- [x] `design/screenshots/details/page-all-seasons-dark.png` · details · The All seasons page of a show
- [x] `design/screenshots/details/page-all-seasons-light.png` · details · The All seasons page of a show
- [x] `design/screenshots/details/page-season-dark.png` · details · A season's page with its episodes
- [x] `design/screenshots/details/page-season-light.png` · details · A season's page with its episodes
- [x] `design/screenshots/details/page-season-anime-dark.png` · details · A season's page of an anime series
- [x] `design/screenshots/details/page-season-anime-light.png` · details · A season's page of an anime series
- [x] `design/screenshots/details/show-many-seasons-dark.png` · details · A show with 29 seasons, the latest airing (seasons set in memory)
- [x] `design/screenshots/details/show-many-seasons-light.png` · details · A show with 29 seasons, the latest airing (seasons set in memory)
- [x] `design/screenshots/details/show-season-announced-dark.png` · details · A show with its next season announced (set in memory)
- [x] `design/screenshots/details/show-season-announced-light.png` · details · A show with its next season announced (set in memory)
- [x] `design/screenshots/details/movie-in-series-dark.png` · details · A movie that is part of a series, with the series in its details
- [x] `design/screenshots/details/movie-in-series-light.png` · details · A movie that is part of a series, with the series in its details
- [x] `design/screenshots/details/book-in-series-dark.png` · details · A book of a long series, with the series in its details
- [x] `design/screenshots/details/book-in-series-light.png` · details · A book of a long series, with the series in its details
- [x] `design/screenshots/details/series-pane-dark.png` · details · A movie series in the details pane
- [x] `design/screenshots/details/series-pane-light.png` · details · A movie series in the details pane
- [x] `design/screenshots/details/series-all-volumes-dark.png` · details · A long book series in the details pane, one volume marked
- [x] `design/screenshots/details/series-all-volumes-light.png` · details · A long book series in the details pane, one volume marked
- [x] `design/screenshots/details/series-part-dark.png` · details · A part of a series opened from the series pane
- [x] `design/screenshots/details/series-part-light.png` · details · A part of a series opened from the series pane

## covers

- [x] `design/screenshots/covers/viewer-dark.png` · covers · The cover viewer: a movie's cover large over the window
- [x] `design/screenshots/covers/viewer-light.png` · covers · The cover viewer: a movie's cover large over the window
- [x] `design/screenshots/covers/viewer-album-dark.png` · covers · The cover viewer on an album's square cover
- [x] `design/screenshots/covers/viewer-album-light.png` · covers · The cover viewer on an album's square cover
- [x] `design/screenshots/covers/viewer-series-dark.png` · covers · The cover viewer on a part of a series, with ‹ and › through the parts
- [x] `design/screenshots/covers/viewer-series-light.png` · covers · The cover viewer on a part of a series, with ‹ and › through the parts
- [x] `design/screenshots/covers/pick-movie-dark.png` · covers · Pick a cover beside the viewer, for a movie
- [x] `design/screenshots/covers/pick-movie-light.png` · covers · Pick a cover beside the viewer, for a movie
- [x] `design/screenshots/covers/pick-book-dark.png` · covers · Pick a cover for a book, with the covers of its sources
- [x] `design/screenshots/covers/pick-book-light.png` · covers · Pick a cover for a book, with the covers of its sources
- [x] `design/screenshots/covers/pick-album-dark.png` · covers · Pick a cover for an album: square tiles
- [x] `design/screenshots/covers/pick-album-light.png` · covers · Pick a cover for an album: square tiles
- [x] `design/screenshots/covers/pick-game-dark.png` · covers · Pick a cover for a game
- [x] `design/screenshots/covers/pick-game-light.png` · covers · Pick a cover for a game
- [x] `design/screenshots/covers/pick-yours-dark.png` · covers · Pick a cover for a title that shows a cover of the owner's own
- [x] `design/screenshots/covers/pick-yours-light.png` · covers · Pick a cover for a title that shows a cover of the owner's own
- [x] `design/screenshots/covers/pick-uploaded-dark.png` · covers · Pick a cover after a wide picture was uploaded (to the copy), which offers Adjust
- [x] `design/screenshots/covers/pick-uploaded-light.png` · covers · Pick a cover after a wide picture was uploaded (to the copy), which offers Adjust
- [x] `design/screenshots/covers/fit-your-cover-dark.png` · covers · Fit your cover: the uploaded picture cropped to fill
- [x] `design/screenshots/covers/fit-your-cover-light.png` · covers · Fit your cover: the uploaded picture cropped to fill
- [x] `design/screenshots/covers/fit-your-cover-whole-dark.png` · covers · Fit your cover: the whole picture over its blur
- [x] `design/screenshots/covers/fit-your-cover-whole-light.png` · covers · Fit your cover: the whole picture over its blur
- [x] `design/screenshots/covers/pick-other-files-dark.png` · covers · Pick a cover with the folder's other files unfolded
- [x] `design/screenshots/covers/pick-other-files-light.png` · covers · Pick a cover with the folder's other files unfolded
- [x] `design/screenshots/covers/series-cover-dark.png` · covers · Which part's cover stands for a series
- [x] `design/screenshots/covers/series-cover-light.png` · covers · Which part's cover stands for a series
- [x] `design/screenshots/covers/artist-photo-dark.png` · covers · An artist's photo large over the window
- [x] `design/screenshots/covers/artist-photo-light.png` · covers · An artist's photo large over the window
- [x] `design/screenshots/covers/artist-photo-pick-dark.png` · covers · Pick a cover for an artist's photo
- [x] `design/screenshots/covers/artist-photo-pick-light.png` · covers · Pick a cover for an artist's photo
- [x] `design/screenshots/covers/artist-photo-others-dark.png` · covers · Pick a cover for an artist, with the other artists of the name
- [x] `design/screenshots/covers/artist-photo-others-light.png` · covers · Pick a cover for an artist, with the other artists of the name

## add

- [x] `design/screenshots/add/add-empty-dark.png` · add · Add entry as it opens, before anything is typed
- [x] `design/screenshots/add/add-empty-light.png` · add · Add entry as it opens, before anything is typed
- [x] `design/screenshots/add/add-movie-results-dark.png` · add · Add: the online matches for a movie ("alien")
- [x] `design/screenshots/add/add-movie-results-light.png` · add · Add: the online matches for a movie ("alien")
- [x] `design/screenshots/add/add-movie-picked-dark.png` · add · Add: a movie filled in from its online match
- [x] `design/screenshots/add/add-movie-picked-light.png` · add · Add: a movie filled in from its online match
- [x] `design/screenshots/add/add-show-results-dark.png` · add · Add: the online matches for a show ("severance")
- [x] `design/screenshots/add/add-show-results-light.png` · add · Add: the online matches for a show ("severance")
- [x] `design/screenshots/add/add-show-picked-dark.png` · add · Add: a show filled in from its online match
- [x] `design/screenshots/add/add-show-picked-light.png` · add · Add: a show filled in from its online match
- [x] `design/screenshots/add/add-book-results-dark.png` · add · Add: the online matches for a book ("dracula")
- [x] `design/screenshots/add/add-book-results-light.png` · add · Add: the online matches for a book ("dracula")
- [x] `design/screenshots/add/add-book-picked-dark.png` · add · Add: a book filled in from its online match
- [x] `design/screenshots/add/add-book-picked-light.png` · add · Add: a book filled in from its online match
- [x] `design/screenshots/add/add-game-results-dark.png` · add · Add: the online matches for a game ("castlevania")
- [x] `design/screenshots/add/add-game-results-light.png` · add · Add: the online matches for a game ("castlevania")
- [x] `design/screenshots/add/add-game-picked-dark.png` · add · Add: a game filled in from its online match
- [x] `design/screenshots/add/add-game-picked-light.png` · add · Add: a game filled in from its online match
- [x] `design/screenshots/add/add-album-results-dark.png` · add · Add: the online matches for a album ("rumours")
- [x] `design/screenshots/add/add-album-results-light.png` · add · Add: the online matches for a album ("rumours")
- [x] `design/screenshots/add/add-album-picked-dark.png` · add · Add: a album filled in from its online match
- [x] `design/screenshots/add/add-album-picked-light.png` · add · Add: a album filled in from its online match
- [x] `design/screenshots/add/add-anime-results-dark.png` · add · Add: the online matches for a anime ("frieren")
- [x] `design/screenshots/add/add-anime-results-light.png` · add · Add: the online matches for a anime ("frieren")
- [x] `design/screenshots/add/add-anime-picked-dark.png` · add · Add: a anime filled in from its online match
- [x] `design/screenshots/add/add-anime-picked-light.png` · add · Add: a anime filled in from its online match
- [x] `design/screenshots/add/add-song-results-dark.png` · add · Add: Music's lookup on Songs
- [x] `design/screenshots/add/add-song-results-light.png` · add · Add: Music's lookup on Songs
- [x] `design/screenshots/add/add-song-picked-dark.png` · add · Add: a song filled in from its online match
- [x] `design/screenshots/add/add-song-picked-light.png` · add · Add: a song filled in from its online match
- [x] `design/screenshots/add/add-music-artist-dark.png` · add · Add: Music's lookup inside a matching artist
- [x] `design/screenshots/add/add-music-artist-light.png` · add · Add: Music's lookup inside a matching artist
- [x] `design/screenshots/add/add-music-extended-dark.png` · add · Add: Music's lookup after the extended search
- [x] `design/screenshots/add/add-music-extended-light.png` · add · Add: Music's lookup after the extended search
- [ ] `design/screenshots/add/add-song-versions-dark.png` · add · Add: the releases of a song ("2 versions") **Not captured:** not run yet.
- [ ] `design/screenshots/add/add-song-versions-light.png` · add · Add: the releases of a song ("2 versions") **Not captured:** not run yet.
- [ ] `design/screenshots/add/add-music-all-songs-filter-dark.png` · add · Add: an artist's songs in their sections, filtered **Not captured:** not run yet.
- [ ] `design/screenshots/add/add-music-all-songs-filter-light.png` · add · Add: an artist's songs in their sections, filtered **Not captured:** not run yet.
- [ ] `design/screenshots/add/add-song-results-checking-dark.png` · add · Add: a song search while the releases are checked (held) **Not captured:** not run yet.
- [ ] `design/screenshots/add/add-song-results-checking-light.png` · add · Add: a song search while the releases are checked (held) **Not captured:** not run yet.
- [ ] `design/screenshots/add/add-song-versions-checking-dark.png` · add · Add: the releases of a song while more may come (held) **Not captured:** not run yet.
- [ ] `design/screenshots/add/add-song-versions-checking-light.png` · add · Add: the releases of a song while more may come (held) **Not captured:** not run yet.
- [ ] `design/screenshots/add/add-music-all-songs-loading-dark.png` · add · Add: an artist's songs still loading, filtered (held) **Not captured:** not run yet.
- [ ] `design/screenshots/add/add-music-all-songs-loading-light.png` · add · Add: an artist's songs still loading, filtered (held) **Not captured:** not run yet.
- [x] `design/screenshots/add/add-by-hand-dark.png` · add · Add: the form filled in by hand, no lookup
- [x] `design/screenshots/add/add-by-hand-light.png` · add · Add: the form filled in by hand, no lookup
- [x] `design/screenshots/add/add-no-matches-dark.png` · add · Add: a lookup with no matches
- [x] `design/screenshots/add/add-no-matches-light.png` · add · Add: a lookup with no matches
- [x] `design/screenshots/add/add-platform-picker-dark.png` · add · Add: the game lookup's platform picker
- [x] `design/screenshots/add/add-platform-picker-light.png` · add · Add: the game lookup's platform picker
- [x] `design/screenshots/add/add-platform-picker-search-dark.png` · add · Add: the platform picker while searching it
- [x] `design/screenshots/add/add-platform-picker-search-light.png` · add · Add: the platform picker while searching it
- [x] `design/screenshots/add/add-lookup-offline-dark.png` · add · Add: the lookup offline
- [x] `design/screenshots/add/add-lookup-offline-light.png` · add · Add: the lookup offline
- [x] `design/screenshots/add/add-lookup-not-set-up-dark.png` · add · Add: the lookup with no API key set up
- [x] `design/screenshots/add/add-lookup-not-set-up-light.png` · add · Add: the lookup with no API key set up
- [x] `design/screenshots/add/add-lookup-failed-dark.png` · add · Add: the lookup failed
- [x] `design/screenshots/add/add-lookup-failed-light.png` · add · Add: the lookup failed
- [x] `design/screenshots/add/add-lookup-partial-dark.png` · add · Add: one of the lookup's sources did not answer
- [x] `design/screenshots/add/add-lookup-partial-light.png` · add · Add: one of the lookup's sources did not answer
- [x] `design/screenshots/add/add-lookup-partial-none-dark.png` · add · Add: no matches, and one source did not answer
- [x] `design/screenshots/add/add-lookup-partial-none-light.png` · add · Add: no matches, and one source did not answer
- [x] `design/screenshots/add/add-lookup-loading-dark.png` · add · Add: the lookup while it searches
- [x] `design/screenshots/add/add-lookup-loading-light.png` · add · Add: the lookup while it searches
- [x] `design/screenshots/add/add-song-from-saved-album-dark.png` · add · Add: a song from an album that is saved, and what to do about it
- [x] `design/screenshots/add/add-song-from-saved-album-light.png` · add · Add: a song from an album that is saved, and what to do about it
- [x] `design/screenshots/add/add-album-with-saved-songs-dark.png` · add · Add: an album some of whose songs are saved, and what to do about them
- [x] `design/screenshots/add/add-album-with-saved-songs-light.png` · add · Add: an album some of whose songs are saved, and what to do about them

## edit

- [x] `design/screenshots/edit/edit-movie-dark.png` · edit · Edit entry on a movie
- [x] `design/screenshots/edit/edit-movie-light.png` · edit · Edit entry on a movie
- [x] `design/screenshots/edit/edit-show-dark.png` · edit · Edit entry on a show
- [x] `design/screenshots/edit/edit-show-light.png` · edit · Edit entry on a show
- [x] `design/screenshots/edit/edit-book-dark.png` · edit · Edit entry on a book
- [x] `design/screenshots/edit/edit-book-light.png` · edit · Edit entry on a book
- [x] `design/screenshots/edit/edit-game-dark.png` · edit · Edit entry on a game
- [x] `design/screenshots/edit/edit-game-light.png` · edit · Edit entry on a game
- [x] `design/screenshots/edit/edit-album-dark.png` · edit · Edit entry on a album
- [x] `design/screenshots/edit/edit-album-light.png` · edit · Edit entry on a album
- [x] `design/screenshots/edit/edit-song-dark.png` · edit · Edit entry on a song
- [x] `design/screenshots/edit/edit-song-light.png` · edit · Edit entry on a song
- [x] `design/screenshots/edit/edit-anime-dark.png` · edit · Edit entry on a anime
- [x] `design/screenshots/edit/edit-anime-light.png` · edit · Edit entry on a anime
- [x] `design/screenshots/edit/edit-book-in-series-dark.png` · edit · Edit entry on a book of a series, with the series fields
- [x] `design/screenshots/edit/edit-book-in-series-light.png` · edit · Edit entry on a book of a series, with the series fields
- [x] `design/screenshots/edit/edit-look-up-again-dark.png` · edit · Edit: Look up again, with the matches beside the form
- [x] `design/screenshots/edit/edit-look-up-again-light.png` · edit · Edit: Look up again, with the matches beside the form
- [x] `design/screenshots/edit/edit-pick-cover-dark.png` · edit · Edit: Pick a cover from the form
- [x] `design/screenshots/edit/edit-pick-cover-light.png` · edit · Edit: Pick a cover from the form
- [x] `design/screenshots/edit/edit-rating-dark.png` · edit · Edit: the form's rating picker
- [x] `design/screenshots/edit/edit-rating-light.png` · edit · Edit: the form's rating picker
- [x] `design/screenshots/edit/edit-tag-picker-dark.png` · edit · Edit: the form's tag picker
- [x] `design/screenshots/edit/edit-tag-picker-light.png` · edit · Edit: the form's tag picker
- [x] `design/screenshots/edit/edit-tag-picker-search-dark.png` · edit · Edit: the tag picker with a search that names tags
- [x] `design/screenshots/edit/edit-tag-picker-search-light.png` · edit · Edit: the tag picker with a search that names tags
- [x] `design/screenshots/edit/edit-tag-picker-group-dark.png` · edit · Edit: the tag picker inside a long group
- [x] `design/screenshots/edit/edit-tag-picker-group-light.png` · edit · Edit: the tag picker inside a long group
- [x] `design/screenshots/edit/edit-new-tag-dark.png` · edit · Edit: a new tag, and which group it goes in
- [x] `design/screenshots/edit/edit-new-tag-light.png` · edit · Edit: a new tag, and which group it goes in
- [x] `design/screenshots/edit/edit-tag-menu-dark.png` · edit · Edit: the right-click menu on a tag in the picker
- [x] `design/screenshots/edit/edit-tag-menu-light.png` · edit · Edit: the right-click menu on a tag in the picker
- [x] `design/screenshots/edit/edit-tag-categories-dark.png` · edit · Edit: a tag's Categories dialog
- [x] `design/screenshots/edit/edit-tag-categories-light.png` · edit · Edit: a tag's Categories dialog
- [ ] `design/screenshots/edit/edit-tag-add-to-dark.png` · edit · Edit: the tag picker searching a tag by its name, with Add to another category **Not captured:** not run yet.
- [ ] `design/screenshots/edit/edit-tag-add-to-light.png` · edit · Edit: the tag picker searching a tag by its name, with Add to another category **Not captured:** not run yet.
- [ ] `design/screenshots/edit/edit-tag-categories-shared-dark.png` · edit · Edit: the Categories dialog from Add to another category, a second one picked **Not captured:** not run yet.
- [ ] `design/screenshots/edit/edit-tag-categories-shared-light.png` · edit · Edit: the Categories dialog from Add to another category, a second one picked **Not captured:** not run yet.
- [ ] `design/screenshots/edit/edit-music-new-tag-composers-dark.png` · edit · Edit: a new tag on an album with the Composers group turned on **Not captured:** not run yet.
- [ ] `design/screenshots/edit/edit-music-new-tag-composers-light.png` · edit · Edit: a new tag on an album with the Composers group turned on **Not captured:** not run yet.
- [ ] `design/screenshots/edit/edit-music-tag-picker-composers-dark.png` · edit · Edit: an album's tag picker with composers in the Composers group **Not captured:** not run yet.
- [ ] `design/screenshots/edit/edit-music-tag-picker-composers-light.png` · edit · Edit: an album's tag picker with composers in the Composers group **Not captured:** not run yet.
- [x] `design/screenshots/edit/edit-season-menu-dark.png` · edit · Edit: a season's status menu in the form
- [x] `design/screenshots/edit/edit-season-menu-light.png` · edit · Edit: a season's status menu in the form
- [x] `design/screenshots/edit/edit-split-show-dark.png` · edit · Edit: the Split into dialog for a show
- [x] `design/screenshots/edit/edit-split-show-light.png` · edit · Edit: the Split into dialog for a show
- [x] `design/screenshots/edit/edit-split-anime-dark.png` · edit · Edit: the Split into dialog for an anime series
- [x] `design/screenshots/edit/edit-split-anime-light.png` · edit · Edit: the Split into dialog for an anime series
- [x] `design/screenshots/edit/edit-split-by-hand-dark.png` · edit · Edit: Split into with the last way picked
- [x] `design/screenshots/edit/edit-split-by-hand-light.png` · edit · Edit: Split into with the last way picked
- [x] `design/screenshots/edit/tracks-dialog-dark.png` · edit · The Tracks dialog on an album with no online match, with rows typed and lines pasted
- [x] `design/screenshots/edit/tracks-dialog-light.png` · edit · The Tracks dialog on an album with no online match, with rows typed and lines pasted

## dialogs

- [x] `design/screenshots/dialogs/delete-entry-dark.png` · dialogs · Delete entry: the confirmation
- [x] `design/screenshots/dialogs/delete-entry-light.png` · dialogs · Delete entry: the confirmation
- [x] `design/screenshots/dialogs/delete-entry-with-covers-dark.png` · dialogs · Delete entry on a title with covers of the owner's own, which it offers to delete too
- [x] `design/screenshots/dialogs/delete-entry-with-covers-light.png` · dialogs · Delete entry on a title with covers of the owner's own, which it offers to delete too
- [x] `design/screenshots/dialogs/add-to-plan-dark.png` · dialogs · Add to plan: the plans to tick
- [x] `design/screenshots/dialogs/add-to-plan-light.png` · dialogs · Add to plan: the plans to tick
- [x] `design/screenshots/dialogs/season-dropped-dark.png` · dialogs · A season the lookup no longer lists: keep it or remove it
- [x] `design/screenshots/dialogs/season-dropped-light.png` · dialogs · A season the lookup no longer lists: keep it or remove it
- [x] `design/screenshots/dialogs/token-warning-dark.png` · dialogs · The token expiry warning over the window
- [x] `design/screenshots/dialogs/token-warning-light.png` · dialogs · The token expiry warning over the window
- [x] `design/screenshots/dialogs/conflict-dark.png` · dialogs · Keep which copy? The sync conflict dialog
- [x] `design/screenshots/dialogs/conflict-light.png` · dialogs · Keep which copy? The sync conflict dialog
- [x] `design/screenshots/dialogs/unreadable-dark.png` · dialogs · The dialog for a library file on GitHub that cannot be read
- [x] `design/screenshots/dialogs/unreadable-light.png` · dialogs · The dialog for a library file on GitHub that cannot be read
- [x] `design/screenshots/dialogs/disconnect-dark.png` · dialogs · Disconnect repository: the confirmation
- [x] `design/screenshots/dialogs/disconnect-light.png` · dialogs · Disconnect repository: the confirmation
- [x] `design/screenshots/dialogs/disconnect-keep-or-delete-dark.png` · dialogs · Disconnect: keep the library on this computer or delete it
- [x] `design/screenshots/dialogs/disconnect-keep-or-delete-light.png` · dialogs · Disconnect: keep the library on this computer or delete it
- [x] `design/screenshots/dialogs/licenses-dark.png` · dialogs · The open-source licenses dialog
- [x] `design/screenshots/dialogs/licenses-light.png` · dialogs · The open-source licenses dialog
- [x] `design/screenshots/dialogs/keys-dark.png` · dialogs · Keyboard and mouse: every shortcut
- [x] `design/screenshots/dialogs/keys-light.png` · dialogs · Keyboard and mouse: every shortcut
- [x] `design/screenshots/dialogs/keys-recording-dark.png` · dialogs · Keyboard and mouse: a shortcut waiting for its new keys
- [x] `design/screenshots/dialogs/keys-recording-light.png` · dialogs · Keyboard and mouse: a shortcut waiting for its new keys
- [x] `design/screenshots/dialogs/keys-changed-dark.png` · dialogs · Keyboard and mouse: a shortcut changed, with Reset to defaults
- [x] `design/screenshots/dialogs/keys-changed-light.png` · dialogs · Keyboard and mouse: a shortcut changed, with Reset to defaults
- [x] `design/screenshots/dialogs/keys-clash-dark.png` · dialogs · Keyboard and mouse: keys another shortcut has
- [x] `design/screenshots/dialogs/keys-clash-light.png` · dialogs · Keyboard and mouse: keys another shortcut has
- [x] `design/screenshots/dialogs/following-shows-dark.png` · dialogs · The Following window on shows
- [x] `design/screenshots/dialogs/following-shows-light.png` · dialogs · The Following window on shows
- [x] `design/screenshots/dialogs/following-series-dark.png` · dialogs · The Following window on series
- [x] `design/screenshots/dialogs/following-series-light.png` · dialogs · The Following window on series
- [x] `design/screenshots/dialogs/following-authors-dark.png` · dialogs · The Following window on authors
- [x] `design/screenshots/dialogs/following-authors-light.png` · dialogs · The Following window on authors
- [x] `design/screenshots/dialogs/following-artists-dark.png` · dialogs · The Following window on artists
- [x] `design/screenshots/dialogs/following-artists-light.png` · dialogs · The Following window on artists
- [x] `design/screenshots/dialogs/following-directors-dark.png` · dialogs · The Following window on directors
- [x] `design/screenshots/dialogs/following-directors-light.png` · dialogs · The Following window on directors
- [x] `design/screenshots/dialogs/following-studios-dark.png` · dialogs · The Following window on studios
- [x] `design/screenshots/dialogs/following-studios-light.png` · dialogs · The Following window on studios
- [x] `design/screenshots/dialogs/following-actors-dark.png` · dialogs · The Following window on actors
- [x] `design/screenshots/dialogs/following-actors-light.png` · dialogs · The Following window on actors
- [x] `design/screenshots/dialogs/following-search-dark.png` · dialogs · The Following window while searching the artists
- [x] `design/screenshots/dialogs/following-search-light.png` · dialogs · The Following window while searching the artists
- [x] `design/screenshots/dialogs/following-from-coming-soon-dark.png` · dialogs · The Following window opened from Coming soon
- [x] `design/screenshots/dialogs/following-from-coming-soon-light.png` · dialogs · The Following window opened from Coming soon

## menus

- [x] `design/screenshots/menus/filter-dark.png` · menus · The Filter popover
- [x] `design/screenshots/menus/filter-light.png` · menus · The Filter popover
- [x] `design/screenshots/menus/filter-rating-dark.png` · menus · The Filter popover with a rating and a decade picked
- [x] `design/screenshots/menus/filter-rating-light.png` · menus · The Filter popover with a rating and a decade picked
- [x] `design/screenshots/menus/sort-dark.png` · menus · The Sort menu
- [x] `design/screenshots/menus/sort-light.png` · menus · The Sort menu
- [x] `design/screenshots/menus/sort-music-dark.png` · menus · The Sort menu on Music's Albums tab
- [x] `design/screenshots/menus/sort-music-light.png` · menus · The Sort menu on Music's Albums tab
- [x] `design/screenshots/menus/tag-filter-picker-dark.png` · menus · The toolbar's tag picker, to filter by tags
- [x] `design/screenshots/menus/tag-filter-picker-light.png` · menus · The toolbar's tag picker, to filter by tags
- [x] `design/screenshots/menus/tag-filter-picker-group-dark.png` · menus · The toolbar's tag picker inside a long group
- [x] `design/screenshots/menus/tag-filter-picker-group-light.png` · menus · The toolbar's tag picker inside a long group
- [x] `design/screenshots/menus/menu-title-dark.png` · menus · The right-click menu on a title
- [x] `design/screenshots/menus/menu-title-light.png` · menus · The right-click menu on a title
- [x] `design/screenshots/menus/menu-title-status-dark.png` · menus · The right-click menu with its Status submenu
- [x] `design/screenshots/menus/menu-title-status-light.png` · menus · The right-click menu with its Status submenu
- [x] `design/screenshots/menus/menu-title-plan-dark.png` · menus · The right-click menu with its Add to plan submenu
- [x] `design/screenshots/menus/menu-title-plan-light.png` · menus · The right-click menu with its Add to plan submenu
- [x] `design/screenshots/menus/menu-song-dark.png` · menus · The right-click menu on a song's row
- [x] `design/screenshots/menus/menu-song-light.png` · menus · The right-click menu on a song's row
- [x] `design/screenshots/menus/menu-artist-dark.png` · menus · The right-click menu on an artist
- [x] `design/screenshots/menus/menu-artist-light.png` · menus · The right-click menu on an artist
- [x] `design/screenshots/menus/menu-series-dark.png` · menus · The right-click menu on a series' row
- [x] `design/screenshots/menus/menu-series-light.png` · menus · The right-click menu on a series' row
- [x] `design/screenshots/menus/menu-home-dark.png` · menus · The right-click menu on a title on Home
- [x] `design/screenshots/menus/menu-home-light.png` · menus · The right-click menu on a title on Home
- [x] `design/screenshots/menus/menu-found-dark.png` · menus · The right-click menu on a title Discover found
- [x] `design/screenshots/menus/menu-found-light.png` · menus · The right-click menu on a title Discover found
- [x] `design/screenshots/menus/menu-just-released-dark.png` · menus · The right-click menu on a row of Just released
- [x] `design/screenshots/menus/menu-just-released-light.png` · menus · The right-click menu on a row of Just released
- [x] `design/screenshots/menus/type-coming-soon-popover-dark.png` · menus · A type's Coming soon popover, from its panel
- [x] `design/screenshots/menus/type-coming-soon-popover-light.png` · menus · A type's Coming soon popover, from its panel

## coming-soon

- [x] `design/screenshots/coming-soon/library-list-dark.png` · coming-soon · Coming soon, what is coming of the library's own, in the list view
- [x] `design/screenshots/coming-soon/library-list-light.png` · coming-soon · Coming soon, what is coming of the library's own, in the list view
- [x] `design/screenshots/coming-soon/discover-list-dark.png` · coming-soon · Coming soon, what Discover found, in the list view
- [x] `design/screenshots/coming-soon/discover-list-light.png` · coming-soon · Coming soon, what Discover found, in the list view
- [x] `design/screenshots/coming-soon/all-list-dark.png` · coming-soon · Coming soon, both together, in the list view
- [x] `design/screenshots/coming-soon/all-list-light.png` · coming-soon · Coming soon, both together, in the list view
- [x] `design/screenshots/coming-soon/all-grid-dark.png` · coming-soon · Coming soon, everything, in the grid view
- [x] `design/screenshots/coming-soon/all-grid-light.png` · coming-soon · Coming soon, everything, in the grid view
- [x] `design/screenshots/coming-soon/all-text-dark.png` · coming-soon · Coming soon, everything, in the text view
- [x] `design/screenshots/coming-soon/all-text-light.png` · coming-soon · Coming soon, everything, in the text view
- [x] `design/screenshots/coming-soon/discover-grid-dark.png` · coming-soon · Coming soon's Discover in the grid view
- [x] `design/screenshots/coming-soon/discover-grid-light.png` · coming-soon · Coming soon's Discover in the grid view
- [x] `design/screenshots/coming-soon/discover-title-dark.png` · coming-soon · A title Discover found, selected: its preview in the panel
- [x] `design/screenshots/coming-soon/discover-title-light.png` · coming-soon · A title Discover found, selected: its preview in the panel
- [x] `design/screenshots/coming-soon/discover-cover-dark.png` · coming-soon · The cover of a title Discover found, large
- [x] `design/screenshots/coming-soon/discover-cover-light.png` · coming-soon · The cover of a title Discover found, large
- [x] `design/screenshots/coming-soon/one-type-dark.png` · coming-soon · Coming soon with only Games
- [x] `design/screenshots/coming-soon/one-type-light.png` · coming-soon · Coming soon with only Games
- [x] `design/screenshots/coming-soon/hidden-dark.png` · coming-soon · Coming soon with a title marked Not interested, and the hidden ones shown
- [x] `design/screenshots/coming-soon/hidden-light.png` · coming-soon · Coming soon with a title marked Not interested, and the hidden ones shown
- [x] `design/screenshots/coming-soon/selected-dark.png` · coming-soon · Coming soon with one of the library's titles selected
- [x] `design/screenshots/coming-soon/selected-light.png` · coming-soon · Coming soon with one of the library's titles selected
- [x] `design/screenshots/coming-soon/nothing-dark.png` · coming-soon · Coming soon with nothing on its way (a day far ahead, Discover off)
- [x] `design/screenshots/coming-soon/nothing-light.png` · coming-soon · Coming soon with nothing on its way (a day far ahead, Discover off)

## plans

- [x] `design/screenshots/plans/all-plans-dark.png` · plans · All plans: every plan as a card
- [x] `design/screenshots/plans/all-plans-light.png` · plans · All plans: every plan as a card
- [x] `design/screenshots/plans/plan-halloween-2026-dark.png` · plans · The plan Halloween 2026: This plan, its checklist
- [x] `design/screenshots/plans/plan-halloween-2026-light.png` · plans · The plan Halloween 2026: This plan, its checklist
- [x] `design/screenshots/plans/plan-halloween-2026-all-dark.png` · plans · The plan Halloween 2026: the All tab, everything its tags match
- [x] `design/screenshots/plans/plan-halloween-2026-all-light.png` · plans · The plan Halloween 2026: the All tab, everything its tags match
- [x] `design/screenshots/plans/plan-christmas-2026-dark.png` · plans · The plan Christmas 2026: This plan, its checklist
- [x] `design/screenshots/plans/plan-christmas-2026-light.png` · plans · The plan Christmas 2026: This plan, its checklist
- [x] `design/screenshots/plans/plan-christmas-2026-all-dark.png` · plans · The plan Christmas 2026: the All tab, everything its tags match
- [x] `design/screenshots/plans/plan-christmas-2026-all-light.png` · plans · The plan Christmas 2026: the All tab, everything its tags match
- [x] `design/screenshots/plans/plan-timeline-dark.png` · plans · A plan as a timeline (switched on in memory)
- [x] `design/screenshots/plans/plan-timeline-light.png` · plans · A plan as a timeline (switched on in memory)
- [x] `design/screenshots/plans/plan-cards-dark.png` · plans · A plan's checklist as cards
- [x] `design/screenshots/plans/plan-cards-light.png` · plans · A plan's checklist as cards
- [x] `design/screenshots/plans/plan-covers-dark.png` · plans · A plan's checklist with covers
- [x] `design/screenshots/plans/plan-covers-light.png` · plans · A plan's checklist with covers
- [x] `design/screenshots/plans/plan-no-cards-dark.png` · plans · A plan's checklist as plain rows
- [x] `design/screenshots/plans/plan-no-cards-light.png` · plans · A plan's checklist as plain rows
- [x] `design/screenshots/plans/plan-all-covers-dark.png` · plans · A plan's All tab with covers
- [x] `design/screenshots/plans/plan-all-covers-light.png` · plans · A plan's All tab with covers
- [x] `design/screenshots/plans/plan-entry-dark.png` · plans · A plan with one of its titles selected: the details and the plan's note
- [x] `design/screenshots/plans/plan-entry-light.png` · plans · A plan with one of its titles selected: the details and the plan's note
- [x] `design/screenshots/plans/plan-entry-note-dark.png` · plans · A plan's title with a note being typed for it
- [x] `design/screenshots/plans/plan-entry-note-light.png` · plans · A plan's title with a note being typed for it
- [x] `design/screenshots/plans/plan-entry-calendar-dark.png` · plans · A plan's title with the calendar open, to say when
- [x] `design/screenshots/plans/plan-entry-calendar-light.png` · plans · A plan's title with the calendar open, to say when
- [x] `design/screenshots/plans/plan-drawer-dark.png` · plans · A plan with the panel unpinned: the details as a drawer
- [x] `design/screenshots/plans/plan-drawer-light.png` · plans · A plan with the panel unpinned: the details as a drawer
- [x] `design/screenshots/plans/plan-unpinned-dark.png` · plans · A plan with the panel unpinned and nothing selected
- [x] `design/screenshots/plans/plan-unpinned-light.png` · plans · A plan with the panel unpinned and nothing selected
- [x] `design/screenshots/plans/plan-add-search-dark.png` · plans · A plan while searching the titles to add
- [x] `design/screenshots/plans/plan-add-search-light.png` · plans · A plan while searching the titles to add
- [x] `design/screenshots/plans/plan-glance-left-dark.png` · plans · The plan panel's What's left popover
- [x] `design/screenshots/plans/plan-glance-left-light.png` · plans · The plan panel's What's left popover
- [x] `design/screenshots/plans/plan-glance-types-dark.png` · plans · The plan panel's By type popover
- [x] `design/screenshots/plans/plan-glance-types-light.png` · plans · The plan panel's By type popover
- [x] `design/screenshots/plans/plan-view-menu-dark.png` · plans · A plan's View menu
- [x] `design/screenshots/plans/plan-view-menu-light.png` · plans · A plan's View menu
- [x] `design/screenshots/plans/plan-year-menu-dark.png` · plans · A plan's year menu
- [x] `design/screenshots/plans/plan-year-menu-light.png` · plans · A plan's year menu
- [x] `design/screenshots/plans/new-plan-dark.png` · plans · New plan: the dialog
- [x] `design/screenshots/plans/new-plan-light.png` · plans · New plan: the dialog
- [x] `design/screenshots/plans/new-plan-filled-dark.png` · plans · New plan with a name, a year and the switches set
- [x] `design/screenshots/plans/new-plan-filled-light.png` · plans · New plan with a name, a year and the switches set
- [ ] `design/screenshots/plans/new-plan-dates-dark.png` · plans · New plan: the Dates field's calendar, a period picked **Not captured:** not run yet.
- [ ] `design/screenshots/plans/new-plan-dates-light.png` · plans · New plan: the Dates field's calendar, a period picked **Not captured:** not run yet.
- [x] `design/screenshots/plans/new-plan-tags-dark.png` · plans · New plan: its tag picker
- [x] `design/screenshots/plans/new-plan-tags-light.png` · plans · New plan: its tag picker
- [x] `design/screenshots/plans/edit-plan-dark.png` · plans · Edit plan: the dialog
- [x] `design/screenshots/plans/edit-plan-light.png` · plans · Edit plan: the dialog
- [x] `design/screenshots/plans/delete-plan-dark.png` · plans · Delete plan: the confirmation
- [x] `design/screenshots/plans/delete-plan-light.png` · plans · Delete plan: the confirmation
- [x] `design/screenshots/plans/remove-from-plan-dark.png` · plans · Remove from plan, or delete the title everywhere
- [x] `design/screenshots/plans/remove-from-plan-light.png` · plans · Remove from plan, or delete the title everywhere
- [ ] `design/screenshots/plans/plan-row-menu-dark.png` · plans · The right-click menu on a plan's row **Not captured:** not run yet.
- [ ] `design/screenshots/plans/plan-row-menu-light.png` · plans · The right-click menu on a plan's row **Not captured:** not run yet.
- [ ] `design/screenshots/plans/plan-row-menu-move-dark.png` · plans · A plan row's menu with Move to plan open **Not captured:** not run yet.
- [ ] `design/screenshots/plans/plan-row-menu-move-light.png` · plans · A plan row's menu with Move to plan open **Not captured:** not run yet.
- [ ] `design/screenshots/plans/plan-removed-toast-dark.png` · plans · A title removed from a plan: the Undo toast **Not captured:** not run yet.
- [ ] `design/screenshots/plans/plan-removed-toast-light.png` · plans · A title removed from a plan: the Undo toast **Not captured:** not run yet.

## tags

- [x] `design/screenshots/tags/all-tags-dark.png` · tags · All tags: every tag by group, from the sidebar
- [x] `design/screenshots/tags/all-tags-light.png` · tags · All tags: every tag by group, from the sidebar
- [x] `design/screenshots/tags/all-tags-search-dark.png` · tags · All tags while searching
- [x] `design/screenshots/tags/all-tags-search-light.png` · tags · All tags while searching
- [x] `design/screenshots/tags/tag-grid-dark.png` · tags · A tag picked in the sidebar: everything with it, in the grid view
- [x] `design/screenshots/tags/tag-grid-light.png` · tags · A tag picked in the sidebar: everything with it, in the grid view
- [x] `design/screenshots/tags/tag-list-dark.png` · tags · A tag picked in the sidebar: everything with it, in the list view
- [x] `design/screenshots/tags/tag-list-light.png` · tags · A tag picked in the sidebar: everything with it, in the list view
- [x] `design/screenshots/tags/tag-text-dark.png` · tags · A tag picked in the sidebar: everything with it, in the text view
- [x] `design/screenshots/tags/tag-text-light.png` · tags · A tag picked in the sidebar: everything with it, in the text view
- [x] `design/screenshots/tags/tag-from-all-tags-dark.png` · tags · A director picked from All tags: everything by them
- [x] `design/screenshots/tags/tag-from-all-tags-light.png` · tags · A director picked from All tags: everything by them

## settings

- [x] `design/screenshots/settings/1-appearance-dark.png` · settings · Settings, the Appearance section
- [x] `design/screenshots/settings/1-appearance-light.png` · settings · Settings, the Appearance section
- [x] `design/screenshots/settings/2-library-source-dark.png` · settings · Settings, the Library source section
- [x] `design/screenshots/settings/2-library-source-light.png` · settings · Settings, the Library source section
- [x] `design/screenshots/settings/3-plans-dark.png` · settings · Settings, the Plans section
- [x] `design/screenshots/settings/3-plans-light.png` · settings · Settings, the Plans section
- [x] `design/screenshots/settings/4-movies-dark.png` · settings · Settings, the Movies section
- [x] `design/screenshots/settings/4-movies-light.png` · settings · Settings, the Movies section
- [x] `design/screenshots/settings/5-games-dark.png` · settings · Settings, the Games section
- [x] `design/screenshots/settings/5-games-light.png` · settings · Settings, the Games section
- [x] `design/screenshots/settings/6-music-dark.png` · settings · Settings, the Music section
- [x] `design/screenshots/settings/6-music-light.png` · settings · Settings, the Music section
- [x] `design/screenshots/settings/7-discover-dark.png` · settings · Settings, the Discover section
- [x] `design/screenshots/settings/7-discover-light.png` · settings · Settings, the Discover section
- [x] `design/screenshots/settings/8-keyboard-and-mouse-dark.png` · settings · Settings, the Keyboard and mouse section
- [x] `design/screenshots/settings/8-keyboard-and-mouse-light.png` · settings · Settings, the Keyboard and mouse section
- [x] `design/screenshots/settings/9-about-dark.png` · settings · Settings, the About section
- [x] `design/screenshots/settings/9-about-light.png` · settings · Settings, the About section
- [x] `design/screenshots/settings/music-composers-on-dark.png` · settings · Settings, Music with the Composers tag group turned on
- [x] `design/screenshots/settings/music-composers-on-light.png` · settings · Settings, Music with the Composers tag group turned on
- [x] `design/screenshots/settings/music-composers-held-dark.png` · settings · Settings, Music with composers in the library: the switch on and held
- [x] `design/screenshots/settings/music-composers-held-light.png` · settings · Settings, Music with composers in the library: the switch on and held
- [x] `design/screenshots/settings/theme-light-following-plasma-dark.png` · settings · Settings, Appearance on the System theme
- [x] `design/screenshots/settings/theme-light-following-plasma-light.png` · settings · Settings, Appearance on the System theme
- [x] `design/screenshots/settings/source-local-dark.png` · settings · Settings, Library source with the library kept on this computer
- [x] `design/screenshots/settings/source-local-light.png` · settings · Settings, Library source with the library kept on this computer
- [x] `design/screenshots/settings/source-not-connected-dark.png` · settings · Settings, Library source on a first run
- [x] `design/screenshots/settings/source-not-connected-light.png` · settings · Settings, Library source on a first run
- [x] `design/screenshots/settings/source-conflict-dark.png` · settings · Settings, Library source with a sync conflict
- [x] `design/screenshots/settings/source-conflict-light.png` · settings · Settings, Library source with a sync conflict
- [x] `design/screenshots/settings/source-not-found-dark.png` · settings · Settings, Library source with the file not found
- [x] `design/screenshots/settings/source-not-found-light.png` · settings · Settings, Library source with the file not found
- [x] `design/screenshots/settings/source-token-expired-dark.png` · settings · Settings, Library source with the token expired
- [x] `design/screenshots/settings/source-token-expired-light.png` · settings · Settings, Library source with the token expired
- [x] `design/screenshots/settings/artist-photos-fetching-dark.png` · settings · Library data, the Artist photos row while the photos are fetched
- [x] `design/screenshots/settings/artist-photos-fetching-light.png` · settings · Library data, the Artist photos row while the photos are fetched
- [x] `design/screenshots/settings/artist-photos-paused-dark.png` · settings · Library data, the Artist photos row paused
- [x] `design/screenshots/settings/artist-photos-paused-light.png` · settings · Library data, the Artist photos row paused
- [x] `design/screenshots/settings/artist-photos-stopped-dark.png` · settings · Library data, the Artist photos row after Apple stopped answering
- [x] `design/screenshots/settings/artist-photos-stopped-light.png` · settings · Library data, the Artist photos row after Apple stopped answering
- [x] `design/screenshots/settings/artist-photos-sharper-dark.png` · settings · Library data, the Artist photos row with sharper photos on offer
- [x] `design/screenshots/settings/artist-photos-sharper-light.png` · settings · Library data, the Artist photos row with sharper photos on offer
- [x] `design/screenshots/settings/artist-photos-sharpening-dark.png` · settings · Library data, the Artist photos row while sharper photos are fetched
- [x] `design/screenshots/settings/artist-photos-sharpening-light.png` · settings · Library data, the Artist photos row while sharper photos are fetched
- [x] `design/screenshots/settings/covers-unused-dark.png` · settings · Library data, Your covers: the files no title uses
- [x] `design/screenshots/settings/covers-unused-light.png` · settings · Library data, Your covers: the files no title uses
- [x] `design/screenshots/settings/library-data-row-dark.png` · settings · Settings, the Library data row
- [x] `design/screenshots/settings/library-data-row-light.png` · settings · Settings, the Library data row
- [x] `design/screenshots/settings/library-data-dark.png` · settings · Library data
- [x] `design/screenshots/settings/library-data-light.png` · settings · Library data
- [x] `design/screenshots/settings/link-suggestions-dark.png` · settings · Library data, Review suggestions
- [x] `design/screenshots/settings/link-suggestions-light.png` · settings · Library data, Review suggestions
- [x] `design/screenshots/settings/link-broken-dark.png` · settings · Library data, a broken link
- [x] `design/screenshots/settings/link-broken-light.png` · settings · Library data, a broken link
- [x] `design/screenshots/settings/link-broken-details-dark.png` · settings · A broken album link, its tracks compared
- [x] `design/screenshots/settings/link-broken-details-light.png` · settings · A broken album link, its tracks compared
- [x] `design/screenshots/settings/link-broken-show-dark.png` · settings · A broken show link, its seasons compared
- [x] `design/screenshots/settings/link-broken-show-light.png` · settings · A broken show link, its seasons compared
- [x] `design/screenshots/settings/links-relinked-dark.png` · settings · Library data, Relinked automatically
- [x] `design/screenshots/settings/links-relinked-light.png` · settings · Library data, Relinked automatically
- [x] `design/screenshots/settings/links-not-suggesting-dark.png` · settings · Library data, Not suggesting
- [x] `design/screenshots/settings/links-not-suggesting-light.png` · settings · Library data, Not suggesting
- [x] `design/screenshots/settings/links-nudge-dark.png` · settings · Home, the toast about changed online links
- [x] `design/screenshots/settings/links-nudge-light.png` · settings · Home, the toast about changed online links
- [x] `design/screenshots/settings/discover-off-dark.png` · settings · Settings, Discover switched off (in memory)
- [x] `design/screenshots/settings/discover-off-light.png` · settings · Settings, Discover switched off (in memory)
- [x] `design/screenshots/settings/discover-checking-dark.png` · settings · Settings, Discover while a check runs
- [x] `design/screenshots/settings/discover-checking-light.png` · settings · Settings, Discover while a check runs

## sync

- [x] `design/screenshots/sync/saving-dark.png` · sync · The sync row: saving two changes
- [x] `design/screenshots/sync/saving-light.png` · sync · The sync row: saving two changes
- [x] `design/screenshots/sync/offline-dark.png` · sync · The sync row: offline with three changes kept
- [x] `design/screenshots/sync/offline-light.png` · sync · The sync row: offline with three changes kept
- [x] `design/screenshots/sync/failed-dark.png` · sync · The sync row: a save that failed, with Retry
- [x] `design/screenshots/sync/failed-light.png` · sync · The sync row: a save that failed, with Retry
- [x] `design/screenshots/sync/not-found-dark.png` · sync · The sync row: the library file not found
- [x] `design/screenshots/sync/not-found-light.png` · sync · The sync row: the library file not found
- [x] `design/screenshots/sync/conflict-dark.png` · sync · The sync row: a conflict, with its banner
- [x] `design/screenshots/sync/conflict-light.png` · sync · The sync row: a conflict, with its banner
- [x] `design/screenshots/sync/unreadable-dark.png` · sync · The sync row: a file on GitHub that cannot be read
- [x] `design/screenshots/sync/unreadable-light.png` · sync · The sync row: a file on GitHub that cannot be read
- [x] `design/screenshots/sync/token-expired-dark.png` · sync · The sync row: the token expired
- [x] `design/screenshots/sync/token-expired-light.png` · sync · The sync row: the token expired
- [x] `design/screenshots/sync/token-expires-soon-dark.png` · sync · The sync row: the token about to expire
- [x] `design/screenshots/sync/token-expires-soon-light.png` · sync · The sync row: the token about to expire
- [x] `design/screenshots/sync/conflict-on-plans-dark.png` · sync · The conflict banner on a plan page
- [x] `design/screenshots/sync/conflict-on-plans-light.png` · sync · The conflict banner on a plan page
- [x] `design/screenshots/sync/local-dark.png` · sync · The library kept on this computer, not connected
- [x] `design/screenshots/sync/local-light.png` · sync · The library kept on this computer, not connected

## empty

- [x] `design/screenshots/empty/home-dark.png` · empty · Home with an empty library
- [x] `design/screenshots/empty/home-light.png` · empty · Home with an empty library
- [x] `design/screenshots/empty/movies-dark.png` · empty · Movies with none in the library
- [x] `design/screenshots/empty/movies-light.png` · empty · Movies with none in the library
- [x] `design/screenshots/empty/music-dark.png` · empty · Music with none in the library
- [x] `design/screenshots/empty/music-light.png` · empty · Music with none in the library
- [x] `design/screenshots/empty/coming-soon-dark.png` · empty · Coming soon with an empty library and Discover off
- [x] `design/screenshots/empty/coming-soon-light.png` · empty · Coming soon with an empty library and Discover off
- [x] `design/screenshots/empty/plans-dark.png` · empty · All plans with no plan yet
- [x] `design/screenshots/empty/plans-light.png` · empty · All plans with no plan yet
- [x] `design/screenshots/empty/all-tags-dark.png` · empty · All tags with no tag yet
- [x] `design/screenshots/empty/all-tags-light.png` · empty · All tags with no tag yet
- [x] `design/screenshots/empty/following-dark.png` · empty · The Following window with nothing to follow
- [x] `design/screenshots/empty/following-light.png` · empty · The Following window with nothing to follow
- [x] `design/screenshots/empty/plan-no-items-dark.png` · empty · A new plan with nothing in it yet (made in memory)
- [x] `design/screenshots/empty/plan-no-items-light.png` · empty · A new plan with nothing in it yet (made in memory)
- [x] `design/screenshots/empty/type-filtered-to-nothing-dark.png` · empty · A list filtered until nothing is left, with Reset
- [x] `design/screenshots/empty/type-filtered-to-nothing-light.png` · empty · A list filtered until nothing is left, with Reset
