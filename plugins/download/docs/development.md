# Development

How to build, test and publish this plugin. What it does for a user is in
[README.md](../README.md); the port from Node is specified in [rust-port.md](rust-port.md); how the
plugin system itself works is in Fliks's `server/docs/spec/plugins.md`.

## Build

The plugin is a Rust WebAssembly component (`pluginApi` 3, target `wasm32-wasip2`) over
`fliks-plugin-sdk`.

```sh
rustup target add wasm32-wasip2
cargo build -p fk-plugin-download --release --target wasm32-wasip2   # -> target/wasm32-wasip2/release/fk_plugin_download.wasm
cargo xtask package plugins/download --out dist   # verifies the component, writes dist/fliks.download-<version>.fkplugin
```

`plugin.template.json` is the manifest without `version` and `files`; packaging adds both. A
route, a permission, a job or a settings field is declared there and nowhere else
(`tests/vectors.rs` pins the routes and jobs against the code).

## Kinds, units and history

Video kinds (`movie`, `series`) are acquired; a target of any other kind is refused by the routes
and skipped with a log by the sweeps (`grab::Video`). A `book` is searched only (`torznab::search_book`):
`t=book` with `author`/`title` when the caps advertise them, else `t=search`, under 7020 (ebook, 7000
if only the parent is advertised) for the `text` family and 3030 for `audio`, read from the caps'
category tree (`indexers.capsCategories`). Grabbing and importing a book wait for the host to serve
those families. Each language a book is wished in is its own target: the host calls, the pending-grab
check and the sweep's resume position work per (family, language), and a video call carries no language.
A target's `scope` is empty for a movie, one
season for a season pack and one episode for an episode.

`download_history` keys a grab by `mediaId`, `itemId` (a row of core `items`) and `seasonId` (the
group of a season pack or of an episode). The routes keep answering `episodeId`, which is the
`itemId` when the grab has a group and null otherwise, so a movie's own item is never an episode.

The release routes are `/:id`, `/:id/groups/:groupId` and `/:id/items/:itemId` (`releases` to search,
`grab` to grab). `family` (query on a search, body on a grab) picks the want of a book with several.
A grab answers `{torrentHash, ref}`, `ref` being the queue ref of the row it leads to; with
`replace` in its body it refuses a torrent that is already there (the core's contract: `plugins.md`).

Several rows can hold one torrent (one release grabbed for two media). A row that closes deletes the
torrent and its files only when no other open row (`grabbed`, `importing`, `import_failed`) holds
its hash; `client::delete` is the one place that decides.

## What the core reads

A grab answers `{torrentHash, transfer: {ref, disposition}}`. `ref` is the queue ref of the row the
grab leads to (the one `queue.set` reports). `disposition` is `created` only when the client
affirmed a torrent it did not hold (Transmission's `torrent-added`; for qBittorrent, a hash known
before the add and missing from a list actually read) and no `grabbed`, `importing` or
`import_failed` row holds that hash; `reused` when the client or an open row already held it;
`unknown` otherwise (qBittorrent's list unreadable, an add answered with anything but `Ok.`, or a
hash recovered after the add). A `reused` grab may still answer a new `ref` on the same torrent,
so a host retires an old transfer only on `created`, never because the refs differ.

Limits: qBittorrent's list covers the managed categories only, so a very old 4.x that accepts a
duplicate held in another category can answer `created` for that foreign torrent (its hash is no
managed row's). The hash of a v2-only `.torrent` is the SHA-1 of its info dictionary, not the id
qBittorrent lists it by, so such a row is never matched to its torrent (a tracking gap, not a false
`created`: a held one is refused). An `import_failed` row and a later grab of the same torrent
each hold a row on that one torrent (the grab answers `reused`): removing either deletes it.

The sweep's search (system principal) answers the bare list of at most 3 releases it would grab.
With `summary=1` it answers `{releases, summary}` instead, `releases` being that same list and
`summary` `{total, eligible, returned, rejections: [{code, count}], skipped}`: the releases found and
scored, those it would take before the cap, those answered, and for each code (the core's
rejection codes, then `not_allowed`, `language_not_allowed`, `other_family`,
`format_not_ingestable`, `not_a_season_pack`) the number of releases it passed over. `skipped` is
null when the search ran, else `paused` (automatic acquisition paused), `no_client` (no enabled
download client), `pending_grab` (a grab of the target is pending; not with `replace=1`),
`no_indexer` (no enabled indexer), `no_title` (a special with no episode title to search it by) or
`unwanted` (searched, but the target wants nothing: none eligible). A user's search ignores
`summary`.

## Outbound requests and budgets

Every export that sends sets its guest budget on entry (`rt::budgets`, `src/lib.rs`), and every
request in `src/net.rs` ends by its own timeout or that budget, whichever comes first. The search
runs its indexers concurrently inside one `rt::block_on` with the `*_async` functions; the
blocking `net::send`/`get`/`get_following` must never be called inside it (`block_on` does not
nest). Log through the SDK's `info!`/`warn!`/`error!` (credentials are scrubbed) and pass URLs
through `fliks_plugin_sdk::log::redact_url`.

## Test

```sh
cargo build -p fk-plugin-download --release --target wasm32-wasip2
FLIKS_HARNESS_PG_URL=postgresql://user:pass@host:5432/postgres cargo test -p fk-plugin-download
```

`tests/vectors.rs` replays golden vectors recorded from the TypeScript plugin at `v0.12.1`
(`tests/vectors/gen/gen.ts`). `tests/harness.rs` installs the built component into the real
Fliks host on a scratch database it creates through `FLIKS_HARNESS_PG_URL` (a superuser URL;
`FLIKS_HARNESS_DB_PREFIX` names the database) and drops afterwards, with stub Torznab,
qBittorrent and Transmission servers. Without the URL those tests skip with a warning locally and fail under CI.

## Install it on a dev instance

Upload `dist/fliks.download-<version>.fkplugin` from **Settings → Advanced → Plugins** on a server
with `plugins.allow_unsigned`, or sign it with `cargo xtask package plugins/download --key <dev-key-file>`.

## Publish

Release-please opens a `download` release PR from the conventional commits that touch this folder.
Merging it tags `download-v<version>` and attaches the verified, unsigned
`fliks.download-<version>.fkplugin` (12 MiB budget) to the release. The catalog's `Package plugin`
workflow signs it and replaces the asset; see "WASM plugins" in the catalog README.
