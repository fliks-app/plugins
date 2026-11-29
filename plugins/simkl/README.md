# Simkl

Mirrors the watch history of each user with their own [Simkl](https://simkl.com) account, in both
directions, from the Fliks core `watched` interface.

- **Simkl to Fliks**: completed movies and watched episodes are marked as watched in Fliks, at the
  time Simkl recorded. Titles the library does not hold are skipped.
- **Fliks to Simkl**: what a user finishes in Fliks is added to their Simkl history (`POST /sync/history`)
  with the original watch time. A play that came from Simkl is never sent back.

Only completions sync; un-watching and playback positions do not. Anime (Simkl's `anime` type, numbered
by AniDB) is not pulled, to keep episode numbers aligned with TMDB and TVDB.

## Setup (admin)

Fliks ships no Simkl application. Create your own at <https://simkl.com/settings/developer/> (the PIN
flow, no redirect URI needed), then paste its **client id** in Settings > Plugins > Simkl. Until then
nobody can link an account.

## Linking (each user)

Account > Connected accounts > Simkl > Connect shows a PIN. Enter it at <https://simkl.com/pin>. The
plugin syncs every 30 minutes (job `Reconcile`, also runnable by hand); the first run syncs the whole
history. Disconnecting stops the sync and forgets the token (Simkl tokens do not expire).

## How it syncs

Each run reads `GET /sync/activities` and stops there when the account's `all` timestamp is unchanged
since the last run; otherwise it pulls what changed after that timestamp (`date_from`): completed movies
(`last_watched_at`) and the episodes of shows in the `watching`, `completed`, `hold` and `dropped`
lists (`watched_at` of each episode, with `include_all_episodes=yes`). An episode Simkl gives no time for
(a show marked complete in one action) takes the show's `last_watched_at`. `/sync/all-items` is not
paged by Simkl; a library too large for one response is split by status and falls back to
`include_all_episodes=original`.

Movies and episodes are matched by their TMDB, TVDB and IMDb ids.

## Rate limits

Simkl allows 10 GET and 1 POST per second per app. The plugin spaces its calls accordingly and retries
once after a 429 (`Retry-After`, at most 30 s).

## Build and test

```sh
cargo test -p fk-plugin-simkl --lib
cargo build -p fk-plugin-simkl --release --target wasm32-wasip2
cargo test -p fk-plugin-simkl --test package   # needs the release component
```

## Compatibility

Fliks >= 7.4.0 (the `watched` interface and the Account > Connected accounts page).
