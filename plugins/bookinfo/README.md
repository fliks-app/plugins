# BookInfo

Book works and the volumes of a series from a bookinfo server, the public
[api.bookinfo.pro](https://api.bookinfo.pro) by default. Volunteer-run, no key; set the base URL
in the plugin settings to use your own server.

It owns two namespaces: `fliks.bookinfo:work` (the registry key) and `fliks.bookinfo:series`, declared in
`seriesNamespaces`. For the `book` kind it serves:

- `work`: `GET /work/{id}`, one record per work with its series entries `{name, position, id, namespace}`;
  language, publisher, pages and cover come from the best edition.
- `findBy`: an ISBN to a work id, through `GET /search?q=<isbn>`.
- `lists` `series`, params `namespace` and `id`: `GET /series/{id}` answered as `[{externalId, position}]`.
  An omnibus position (`1-3`, `1, 2, 5`) is dropped, a volume label (`3`, `10.5`, `33A`) kept. One call
  per listing; the volumes' details come from the cached work snapshots (7 days).

Requests carry a `Fliks/<version>` user agent and the host paces them at one per second, burst 2.

Requires Fliks 7.4.0 or later.

## Build and test

```sh
cargo test -p fk-plugin-bookinfo --lib
cargo build -p fk-plugin-bookinfo --release --target wasm32-wasip2
cargo test -p fk-plugin-bookinfo --test package   # needs the release component
```

`--lib` replays the bodies recorded in `plugins/bookinfo/tests/fixtures` through a fake transport.
