# Fliks plugins

The official [Fliks](https://github.com/fliks-app/fliks) plugins, one folder each. Install them
from the plugin catalogue in **Settings → Advanced → Plugins**.

| Folder | Plugin | License |
|---|---|---|
| [`plugins/download`](plugins/download/README.md) | `fliks.download` (Torrent manager): torrent search on Torznab indexers, torrent clients and the grab pipeline | AGPL-3.0-or-later |
| [`plugins/notify`](plugins/notify/README.md) | `fliks.notify`: notification delivery | MIT |
| [`plugins/openlibrary`](plugins/openlibrary/README.md) | `fliks.openlibrary`: book metadata from OpenLibrary | AGPL-3.0-or-later |
| [`plugins/tmdb`](plugins/tmdb/README.md) | `fliks.tmdb`: movie and series metadata from TMDB | AGPL-3.0-or-later |
| [`plugins/bnf`](plugins/bnf/README.md) | `fliks.bnf`: book metadata from the BnF catalogue | AGPL-3.0-or-later |
| [`plugins/googlebooks`](plugins/googlebooks/README.md) | `fliks.googlebooks`: book metadata from Google Books | AGPL-3.0-or-later |
| [`plugins/tvdb`](plugins/tvdb/README.md) | `fliks.tvdb`: movie and series metadata from TheTVDB | AGPL-3.0-or-later |
| [`plugins/audible`](plugins/audible/README.md) | `fliks.audible`: audiobook metadata from the unofficial Audible catalog | AGPL-3.0-or-later |
| [`plugins/audnexus`](plugins/audnexus/README.md) | `fliks.audnexus`: audiobook metadata and chapters from Audnexus | AGPL-3.0-or-later |
| [`plugins/gutenberg`](plugins/gutenberg/README.md) | `fliks.gutenberg`: search Project Gutenberg and add its free ebooks | AGPL-3.0-or-later |
| [`plugins/librivox`](plugins/librivox/README.md) | `fliks.librivox`: search LibriVox and add its free audiobooks | AGPL-3.0-or-later |
| [`plugins/metron`](plugins/metron/README.md) | `fliks.metron`: comic metadata from Metron (your own account) | AGPL-3.0-or-later |
| [`plugins/comicvine`](plugins/comicvine/README.md) | `fliks.comicvine`: comic metadata from Comic Vine (your own key, non-commercial use) | AGPL-3.0-or-later |
| [`plugins/thexem`](plugins/thexem/README.md) | `fliks.thexem`: scene to aired numbering of series from TheXEM | AGPL-3.0-or-later |
| [`plugins/musicbrainz`](plugins/musicbrainz/README.md) | `fliks.musicbrainz`: album, release and artist metadata from MusicBrainz | AGPL-3.0-or-later |
| [`plugins/fanarttv`](plugins/fanarttv/README.md) | `fliks.fanarttv`: artist images and album covers from Fanart.tv | AGPL-3.0-or-later |
| [`plugins/music-lists`](plugins/music-lists/README.md) | `fliks.musiclists`: follow the albums and tracks of ListenBrainz, Last.fm, Spotify, Deezer and MusicBrainz lists | AGPL-3.0-or-later |
| [`plugins/listenbrainz`](plugins/listenbrainz/README.md) | `fliks.listenbrainz`: popular tracks, track popularity and trending music from ListenBrainz (your own token) | AGPL-3.0-or-later |
| [`plugins/lrclib`](plugins/lrclib/README.md) | `fliks.lrclib`: synced and plain lyrics from LRCLIB | AGPL-3.0-or-later |
| [`plugins/trakt`](plugins/trakt/README.md) | `fliks.trakt`: two-way sync of watched state with Trakt | AGPL-3.0-or-later |
| [`plugins/simkl`](plugins/simkl/README.md) | `fliks.simkl`: two-way sync of watched state with Simkl | AGPL-3.0-or-later |
| [`plugins/mdblist`](plugins/mdblist/README.md) | `fliks.mdblist`: two-way sync of watched state with MDBList | AGPL-3.0-or-later |
| [`plugins/bookinfo`](plugins/bookinfo/README.md) | `fliks.bookinfo`: book works and the volumes of a series from a bookinfo server | AGPL-3.0-or-later |
| [`plugins/podcasts`](plugins/podcasts/README.md) | `fliks.podcasts`: podcast feeds, episode downloads and OPML import and export | AGPL-3.0-or-later |

[`crates/provider-common`](crates/provider-common) holds what several provider plugins share (language
codes, the HTTP status mapping, the book and comic models and ISBN); it is a library, not a plugin. Each provider
keeps its own parser and golden fixtures (`src/parse.rs`, `tests/fixtures`).
[`crates/watched-sync`](crates/watched-sync) holds what the watched-state sync plugins share (the `account-link`
routes, per-user tokens and cursors, the reconcile loop and a paced JSON HTTP call); it is a library, not a plugin.
[`crates/direct-source`](crates/direct-source) holds what the plugins that add a book from a free source
share (a redirect-following download, files under `/data`, the resolve and ingest host calls).

Each folder holds its own `LICENSE`, `plugin.template.json`, `migrations/`, `tests/` and `docs/`.
`xtask/` is the shared packaging CLI over the SDK build tooling, and the root `Cargo.toml` pins one
`fliks-plugin-sdk` rev for every plugin.

## Build and test

```sh
rustup target add wasm32-wasip2
cargo xtask package plugins/download --out dist   # verifies the component, writes dist/fliks.download-<version>.fkplugin
cargo test -p fk-plugin-download
```

Per-plugin details are in `<folder>/docs/development.md`.

## Releases

Every folder has its own version, release PR and tag `<folder>-v<version>` (for example
`download-v1.2.0`; `plugins/openlibrary` tags `openlibrary-v<version>`), managed by release-please from conventional commits; commits touching only
another folder do not bump it. Merging a release PR attaches the unsigned `.fkplugin` to the
release; the catalog's `Package plugin` workflow then signs it.

Tags `v<version>` in the former `fk-plugin-download` and `fk-plugin-notify` repositories are
`download-v<version>` and `notify-v<version>` here, with the same history.
