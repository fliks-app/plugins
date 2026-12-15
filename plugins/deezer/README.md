# Deezer catalog

Music search from the public [Deezer](https://www.deezer.com) catalog, as a search-only provider of the
core namespace `deezer` for the `album` kind (`musicSearch`). One `GET /search/autocomplete` answers
albums, artists and tracks together; the plugin never answers identity searches or serves album pages.

No account or key. A 429 or 503, or a Deezer quota error (code 4), is a rate limit.

## Build and test

```sh
cargo test -p fk-plugin-deezer --lib
cargo build -p fk-plugin-deezer --release --target wasm32-wasip2
cargo test -p fk-plugin-deezer --test package   # needs the release component
```

## Compatibility

Built against the provider interface of the Fliks core range declared in its manifest.
