# Trakt

Syncs each user with their [Trakt](https://trakt.tv) account every 30 minutes (job `Reconcile`, also
triggerable by hand), and tells Trakt what they play as it happens.

- Trakt to Fliks: movies and episodes watched on Trakt are marked completed in Fliks (the title must
  match by TMDB, TVDB or IMDb id). `GET /sync/last_activities` is read first: when nothing was watched
  since the last run, the history is not fetched. The history is read page by page, newest first, and a
  run that fails resumes from the last applied page.
- Fliks to Trakt: movies and episodes a user completes on this server are added with
  `POST /sync/history` at their watch time, an episode by its own TMDB, TVDB or IMDb id when the
  server holds one, else by its show's ids, season and number. Plays pulled from Trakt are never pushed back,
  nor those imported from another server or a file.
- Live: start and pause go to `/scrobble/start` and `/scrobble/pause`, the completion to `/scrobble/stop`.
  Stopping before Fliks marks the title watched is a pause, since Trakt counts a stop above 80 % as watched.
  A call that fails or comes late is dropped: the next `Reconcile` pushes the play.
- Ratings of movies, series, seasons and episodes, both ways: the newest wins. A rating cleared in Fliks is
  removed on Trakt; one removed on Trakt stays in Fliks.
- The Trakt watchlist becomes the private playlist "Trakt watchlist" (the next episode of a series).
  With the switch of the account card, off by default, the titles no library holds are requested as the user:
  at most 10 new requests per run, each title once. Turn the switch off for a run, then on, to ask again for the
  refused ones. The Trakt watchlist itself is never changed.

## Setup

1. Create your own Trakt API app at <https://developer.trakt.tv/apps> with the redirect URI
   `urn:ietf:wg:oauth:2.0:oob`. Trakt asks for a linked GitHub account, and from January 1, 2027 it logs out
   the users of any app without one, older apps included.
2. Enter its client ID in the plugin's settings page, and its client secret if it has one: Trakt creates
   new apps without it. The plugin has no credentials of its own.
   A development app accepts you and up to 16 people you invite on Trakt.
3. Each user links their account in Account > Connected accounts > Trakt: Fliks shows a code to
   enter on the Trakt activation page. Linking starts a full sync of that user's history.

The access token lasts 7 days and is renewed with its refresh token when less than a day is left.

## Limits

Trakt allows 1 authenticated write per second and 500 reads per 5 minutes: the plugin spaces reads
600 ms apart, pushes are paced at 1 per second with 50 plays per request, and a 429 is retried after the
`Retry-After` delay. Requests identify as `Fliks-Trakt/<version>`.

Trakt does not deduplicate a play with the same `watched_at`, so a play is pushed once: two plays of a
title within 12 hours are one viewing. Before a push, the Trakt history around those plays is read again and the
ones it holds are left out. A play waits 2 minutes, the time its live call takes, and a run whose pull failed
pushes nothing. Unlinking and linking the same Trakt account again keeps the push position; linking another
account pushes the history to it.

`last_activities` gives the time of the action, not the play date, so a play added on Trakt with a
back-dated `watched_at` does not change the incremental pull's start. A full pull without a start date
therefore runs once a day to catch those; the other runs only read plays since the previous sync date.

An invalid or revoked refresh token, or a 401 from Trakt, unlinks the user: they link again.

## Build and test

```sh
cargo test -p fk-plugin-trakt --lib
cargo build -p fk-plugin-trakt --release --target wasm32-wasip2
cargo test -p fk-plugin-trakt   # needs the release component, and FLIKS_HARNESS_PG_URL for the sync test
```

## Compatibility

Fliks >= 7.8.0 (live plays, the `ratings` and `watchlist` interfaces, the switches of the account card).
