# Podcasts

Podcasts for Fliks, read from their public RSS or Atom feeds. It is a metadata provider and an
acquisition source, so a followed show is kept up to date by the core's normal sweep.

**Metadata provider.** It answers the `fliks.podcasts:feed` namespace for the `podcast` kind. The feed URL
is the identity of a show. `search` takes a name, looked up in the iTunes Search API (public, no key), or a
feed URL, read directly. `work` and each hit are the show (`externalId`, `title`, `author`, `description`,
`artwork`, `language`, `feedUrl`, `episodeCount`, `mediaType`; the URLs only when https) and `children` is its episodes (`guid`, `title`, `publishedAt`, `durationSeconds`,
`enclosureUrl`, `number` when the feed numbers them). Only audio enclosures are listed.

**Acquisition source.** It offers one source, *Podcasts*, for the `podcast` kind (scope
`acquisition:candidates`). The search of an episode answers its enclosure as the only release; the episode
is matched by title, then air date, then number. A grab schedules the download of the enclosure through the
host's guarded HTTP client (episodes up to 192 MiB, redirects followed) and hands the file, named after the
episode title, to the library (`library.ingest`, scope `ingest:write`), which pairs it to the episode. The
transfer under way is stated with `queue.set`; the host retries a failed call. The release picker also lists the
latest 20 episodes of a show.

**OPML.** `GET /opml` exports the followed shows (the want-less targets of the acquisition candidates), `POST /opml` imports an OPML document (at most 500
feeds): each feed becomes a podcast media. The routes are guarded by the `podcasts` permission of the plugin
(`read` to export, `create` to import). When several libraries accept podcasts, set the library id in the
plugin's settings page, which also has the *Import OPML* (a file, at most 100 KiB) and *Export OPML* buttons.

**Politeness.** A feed is fetched with a conditional GET: its `ETag` and `Last-Modified` and the parsed feed
are kept in the plugin data directory, so an unchanged feed costs one `304`. A feed is capped at 12 MiB, the
host paces provider calls at 2 per second, and requests identify as `Fliks-Podcasts/<version>`.

Requires Fliks 7.4.0 or later.

## Build and test

```sh
cargo test -p fk-plugin-podcasts --lib
cargo build -p fk-plugin-podcasts --release --target wasm32-wasip2
cargo test -p fk-plugin-podcasts --test package   # needs the release component
```

`--lib` runs the feed parser, the directory search, the conditional GET and the download against recorded
bodies in `plugins/podcasts/tests/fixtures` through fake transports, with no network.
