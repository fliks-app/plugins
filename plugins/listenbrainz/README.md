# ListenBrainz

Popular tracks, track popularity and trending music from [ListenBrainz](https://listenbrainz.org), as a
discovery provider of the namespace `fliks.listenbrainz:listenbrainz` for the `album` kind. Everything is keyed
by MusicBrainz ids.

- `top-tracks`: the artist's most listened recordings (`/1/popularity/top-recordings-for-artist`), one title once.
- `track-popularity`: one batched `/1/popularity/recording` call; the listen count `n` becomes
  `min(100, 12.5 * log10(n + 1))`. A track without a recording id has none.
- `trending`: the week's sitewide albums, artists or recordings.

A ListenBrainz token is required (`listenbrainzToken`, a secret setting): without it every call answers
`unsupported` and nothing is sent.

## Build and test

```sh
cargo test -p fk-plugin-listenbrainz --lib
cargo build -p fk-plugin-listenbrainz --release --target wasm32-wasip2
cargo test -p fk-plugin-listenbrainz --test package   # needs the release component
```

## Compatibility

Needs a Fliks core that reads the discovery capabilities (`fliks` in the manifest).
