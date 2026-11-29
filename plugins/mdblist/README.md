# MDBList

Mirrors each user's watch history with [MDBList](https://mdblist.com), both ways, every 30 minutes
(job `Reconcile`, also triggerable by hand).

- From MDBList: the completed movies and episodes, with their watch date, are marked watched in Fliks.
- To MDBList: the movies and episodes completed in Fliks are added to the MDBList watched history with
  their watch date. Items without a TMDb, TVDB or IMDb id are skipped.

## Linking

Each user links their own account in Account > Connected accounts > MDBList by pasting their API key.
The key is on the MDBList preferences page (https://mdblist.com/preferences/), in the API section.
There is nothing to configure as an administrator.

## Rate limits

MDBList limits requests per account: 1 000 per day on the free plan, 10 000, 25 000, 100 000 or 250 000
on the paid plans, and at most 1 000 reads and 300 writes per 5 minutes on every plan. The plugin
spaces its calls, and a limit reply ends that user's run; the next run retries.

## Build and test

```sh
cargo test -p fk-plugin-mdblist --lib
cargo build -p fk-plugin-mdblist --release --target wasm32-wasip2
cargo test -p fk-plugin-mdblist --test package   # needs the release component
```

## Compatibility

Fliks >= 7.4.0 (the `watched` interface), below 8.0.0.
