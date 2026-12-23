# Simkl

Mirrors the watch history of each user with their own [Simkl](https://simkl.com) account, in both
directions, from the Fliks core `watched` interface.

- **Simkl to Fliks**: completed movies and watched episodes are marked as watched in Fliks, at the
  time Simkl recorded. Titles the library does not hold are skipped.
- **Fliks to Simkl**: what a user finishes in Fliks is added to their Simkl history (`POST /sync/history`)
  with the original watch time. A play that came from Simkl is never sent back,
  nor one within 12 hours of a play pulled in the same run. A run whose pull failed sends nothing.

Only completions sync; un-watching and playback positions do not. Anime (Simkl's `anime` type, numbered
by AniDB) is not pulled, to keep episode numbers aligned with TMDB and TVDB.

## Setup (admin)

Fliks ships no Simkl application. Register your own **AUTH V2** app at
<https://simkl.com/settings/developer/> with the type "TV, devices & command line" (the device flow, no
redirect URI, no secret: the plugin sends no client secret, so a "Server apps & services" app does not
work), then paste its **client id** in Settings > Plugins > Simkl. Until then nobody can link an account.
An AUTH V1 app cannot be used. AUTH V1 is being retired by Simkl around April 2027.

## Linking (each user)

Account > Connected accounts > Simkl > Connect shows a code. Enter it at <https://simkl.com/pin> and
allow read and write access (`media:read media:write`; a read-only grant is refused). The plugin syncs
every 30 minutes (job `Reconcile`, also runnable by hand); the first run syncs the whole history.

The access token lasts 7 days and is renewed with the refresh token when less than a day is left; the
refresh token lasts 180 days, renewed on each use. A user whose sync stays off for six months, or who
removes the app in Simkl, must link again (the account then shows as not linked). Disconnecting revokes
the grant at Simkl and forgets the tokens.

## How it syncs

Each run reads `GET /sync/activities` and stops there when the account's `all` timestamp is unchanged
since the last run; otherwise it pulls what changed after that timestamp (`date_from`): completed movies
(`last_watched_at`) and the episodes of shows in the `watching`, `completed`, `hold` and `dropped`
lists (`watched_at` of each episode, with `include_all_episodes=yes`). An episode Simkl gives no time for
(a show marked complete in one action) takes the show's `last_watched_at`. `/sync/all-items` is not
paged by Simkl, so the pull is delivered in five steps (the four show statuses, then completed movies);
a run that fails resumes at the next step. A status too large for one response falls back to
`include_all_episodes=original`.

Movies and episodes are matched by their TMDB, TVDB and IMDb ids; only those three are sent to Simkl,
with the show's ids plus season and episode number for an episode (the API documents no
episode-level ids). A pulled episode keeps its own ids when Simkl gives any.

## Rate limits

Simkl allows 10 GET and 1 POST per second, and a daily quota per user account: 500 requests for a free
account, 1,000 PRO, 10,000 VIP, reset at midnight US Eastern and shared with every other app the user
connected. An unchanged account costs one request per run (`/sync/activities`); a changed one about
seven. The plugin spaces its calls accordingly and waits out a 429 (`Retry-After`, up to 3 retries,
within the job deadline); a 429 for the daily quota whose reset is further away ends the run with an
error and the next run tries again. A `400 RATE_LIMIT` (Simkl's 20-second per-user write lock, not a
quota) is retried once after 5 seconds.

## Build and test

```sh
cargo test -p fk-plugin-simkl --lib
cargo build -p fk-plugin-simkl --release --target wasm32-wasip2
cargo test -p fk-plugin-simkl --test package   # needs the release component
```

## Compatibility

Fliks >= 7.4.0 (the `watched` interface and the Account > Connected accounts page).
