# Trakt

Mirrors the watch history of each user with their [Trakt](https://trakt.tv) account, both ways, every
30 minutes (job `Reconcile`, also triggerable by hand).

- Trakt to Fliks: movies and episodes watched on Trakt are marked completed in Fliks (the title must
  match by TMDB, TVDB or IMDb id). `GET /sync/last_activities` is read first: when nothing was watched
  since the last run, the history is not fetched.
- Fliks to Trakt: movies and episodes a user completes on this server are added with
  `POST /sync/history` at their watch time. Plays pulled from Trakt are never pushed back.

## Setup

1. Create your own Trakt API app at <https://trakt.tv/oauth/applications> with the redirect URI
   `urn:ietf:wg:oauth:2.0:oob`.
2. Enter its client ID and client secret in the plugin's settings page. The plugin has no
   credentials of its own.
3. Each user links their account in Account > Connected accounts > Trakt: Fliks shows a code to
   enter on the Trakt activation page. Linking starts a full sync of that user's history.

The access token lasts 7 days and is renewed with its refresh token when less than a day is left.

## Limits

Trakt allows 1 authenticated write per second and 1000 reads per 5 minutes: the plugin spaces its
calls accordingly and pushes 50 plays per request. Trakt does not deduplicate a play with the same
`watched_at`, so a play is pushed once; unlinking and linking again pushes the history again.

A play watched on Trakt with a back-dated `watched_at` after the last sync is not seen: the pull is
anchored on the date of the previous sync.

## Build and test

```sh
cargo test -p fk-plugin-trakt --lib
cargo build -p fk-plugin-trakt --release --target wasm32-wasip2
cargo test -p fk-plugin-trakt --test package   # needs the release component
```

## Compatibility

Fliks >= 7.4.0 (the `watched` interface and the Connected accounts page).
