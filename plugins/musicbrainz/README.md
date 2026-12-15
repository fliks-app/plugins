# MusicBrainz

Album, release and artist metadata from [MusicBrainz](https://musicbrainz.org) for the `album` kind, as
the provider of the core namespace `musicbrainz` (`server/docs/spec/music.md` rules 18 to 24).

- `search` takes free text, a MusicBrainz id or a musicbrainz.org URL, the artist as `author` or
  `author_id`, and re-ranks by exact title, primary type (album, EP, single), release count and, when
  ListenBrainz answers, popularity.
- `artistSearch` and `recordingSearch` answer the `artist` and `recording` targets of an album search
  (`search` with `extra.target`): artists with their type and country, recordings with the release
  group they are listed under (an official plain album first, one entry per title and artist).
- `work` is a release group, `children` its releases, `edition` one release with its tracklist, the
  performer, conductor, composer and lyricist credits and the works a track plays.
- `person` is an artist, `credits` its discography (`{albums}`), `findBy` resolves a Spotify or Deezer
  album id (through the URL relations), an ISRC and a barcode (UPC or EAN).
- `work` carries the group's `genres`, most voted first; the annotation (editor notes) is not an
  overview. `edition` carries each track's ListenBrainz `popularity`, from one batch call per release.
- `lists` answers `trending` with `target` = `album` (the default), `artist` or `recording`: the week's
  most listened of the ListenBrainz sitewide statistics, 30 each, recordings with their release group.
- Covers are the Cover Art Archive's `front-500` of the group and of the release. A merged id is
  answered under its new id: the record's `externalId` differs from the id asked.

Settings: `baseUrl` (a mirror, on your network or not; MusicBrainz when empty) and the secret `listenbrainzToken`, required by
ListenBrainz (no token, no popularity). The host paces the provider at one request a second.

## Build and test

```sh
cargo test -p fk-plugin-musicbrainz --lib
cargo build -p fk-plugin-musicbrainz --release --target wasm32-wasip2
cargo test -p fk-plugin-musicbrainz --test package   # needs the release component
```

`--lib` runs the mapping against the bodies in `plugins/musicbrainz/tests/fixtures`; no network.
