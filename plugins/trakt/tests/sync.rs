#![cfg(not(target_arch = "wasm32"))]
//! The built component against a stub Trakt, under the real host and a scratch Postgres. Needs the release component
//! (`cargo build --release --target wasm32-wasip2`) and `FLIKS_HARNESS_PG_URL`.

use fliks_plugin_sdk::harness::fliks_server::net::guard::{Net, SystemNet};
use fliks_plugin_sdk::harness::{Harness, Setup, until};
use fliks_plugin_sdk::time::rfc3339;
use futures_util::future::BoxFuture;
use serde_json::{Value, json};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio_rustls::{TlsAcceptor, rustls};

const MAX: Duration = Duration::from_secs(30);
const MIN: i64 = 60_000;

/// What Trakt holds for the account, and the writes it got.
#[derive(Default)]
struct Trakt {
    history: Vec<Value>,
    ratings: Vec<Value>,
    watchlist: Vec<Value>,
    token_ttl: i64,
    writes: Vec<(String, Value)>,
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
}

fn movie_row(id: &Value, at_ms: i64) -> Value {
    json!({"type": "movie", "watched_at": rfc3339(at_ms), "movie": {"ids": {"tmdb": id}}})
}

impl Trakt {
    fn answer(&mut self, target: &str, body: Value) -> (u16, Value) {
        let (path, query) = target.split_once('?').unwrap_or((target, ""));
        let first = !query.contains("page=") || query.contains("page=1&");
        let page = |rows: Vec<Value>| (200, if first { rows.into() } else { json!([]) });
        let latest = |rows: &[Value], k: &str| {
            rows.iter()
                .filter_map(|r| r[k].as_str())
                .max()
                .map(str::to_owned)
        };
        match path {
            "/oauth/device/code" => (
                200,
                json!({"device_code": "dc", "user_code": "AB12", "verification_url": "https://trakt.tv/activate",
                       "interval": 5, "expires_in": 600}),
            ),
            "/oauth/device/token" => (
                200,
                json!({"access_token": "at", "refresh_token": "rt", "expires_in": self.token_ttl,
                       "created_at": now_ms() / 1000}),
            ),
            "/users/settings" => (200, json!({"user": {"ids": {"uuid": "u1"}}})),
            "/sync/last_activities" => (
                200,
                json!({"movies": {"watched_at": latest(&self.history, "watched_at"), "rated_at": latest(&self.ratings, "rated_at")},
                       "episodes": {}, "shows": {}, "seasons": {}}),
            ),
            "/sync/history" | "/sync/history/movies" if body.is_null() => {
                page(self.history.clone())
            }
            "/sync/ratings/movies" => page(self.ratings.clone()),
            "/sync/watchlist/movies" => page(self.watchlist.clone()),
            _ if body.is_null() => (200, json!([])),
            _ => {
                match path {
                    "/sync/history" => {
                        for m in body["movies"].as_array().unwrap() {
                            self.history.push(
                                json!({"type": "movie", "watched_at": m["watched_at"], "movie": {"ids": m["ids"]}}),
                            );
                        }
                    }
                    "/scrobble/stop" => self
                        .history
                        .push(movie_row(&body["movie"]["ids"]["tmdb"], now_ms())),
                    _ => {}
                }
                self.writes.push((path.to_owned(), body));
                (201, json!({}))
            }
        }
    }
}

/// Every host is the stub, under a certificate the plugin's host trusts.
struct Stubbed {
    to: SocketAddr,
    tls: SystemNet,
}

impl Net for Stubbed {
    fn lookup(&self, _: &str, port: u16) -> BoxFuture<'static, std::io::Result<Vec<SocketAddr>>> {
        Box::pin(async move { Ok(vec![SocketAddr::from(([1, 1, 1, 1], port))]) })
    }
    fn connect(&self, _: SocketAddr) -> BoxFuture<'static, std::io::Result<TcpStream>> {
        Box::pin(TcpStream::connect(self.to))
    }
    fn tls(&self) -> Arc<rustls::ClientConfig> {
        self.tls.tls()
    }
}

async fn serve(acceptor: TlsAcceptor, s: TcpStream, trakt: Arc<Mutex<Trakt>>) -> Option<()> {
    let mut s = acceptor.accept(s).await.ok()?;
    let (mut buf, mut chunk) = (Vec::new(), [0u8; 4096]);
    let (head, at) = loop {
        let n = s.read(&mut chunk).await.ok().filter(|n| *n > 0)?;
        buf.extend_from_slice(&chunk[..n]);
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break (
                String::from_utf8_lossy(&buf[..i]).to_ascii_lowercase(),
                i + 4,
            );
        }
    };
    let len = head
        .lines()
        .find_map(|l| l.strip_prefix("content-length:")?.trim().parse().ok())
        .unwrap_or(0usize);
    while buf.len() < at + len {
        let n = s.read(&mut chunk).await.ok().filter(|n| *n > 0)?;
        buf.extend_from_slice(&chunk[..n]);
    }
    let body = serde_json::from_slice(&buf[at..]).unwrap_or(Value::Null);
    let target = head.split_whitespace().nth(1)?.to_owned();
    let (status, body) = trakt.lock().unwrap().answer(&target, body);
    let body = body.to_string();
    let out = format!(
        "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
        body.len()
    );
    s.write_all(out.as_bytes()).await.ok()?;
    s.shutdown().await.ok()
}

async fn stub(trakt: Arc<Mutex<Trakt>>) -> Arc<Stubbed> {
    let ca_key = rcgen::KeyPair::generate().unwrap();
    let mut ca = rcgen::CertificateParams::new(Vec::<String>::new()).unwrap();
    ca.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
    let mut roots = rustls::RootCertStore::empty();
    roots
        .add(ca.self_signed(&ca_key).unwrap().der().clone())
        .unwrap();
    let issuer = rcgen::Issuer::new(ca, ca_key);
    let key = rcgen::KeyPair::generate().unwrap();
    let names = vec!["api.trakt.tv".to_owned(), "auth.trakt.tv".to_owned()];
    let leaf = rcgen::CertificateParams::new(names)
        .unwrap()
        .signed_by(&key, &issuer)
        .unwrap();
    let ring = Arc::new(rustls::crypto::ring::default_provider());
    let config = rustls::ServerConfig::builder_with_provider(ring)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(
            vec![leaf.der().clone()],
            rustls::pki_types::PrivateKeyDer::Pkcs8(key.serialize_der().into()),
        )
        .unwrap();
    let acceptor = TlsAcceptor::from(Arc::new(config));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let to = listener.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((s, _)) = listener.accept().await {
            tokio::spawn(serve(acceptor.clone(), s, trakt.clone()));
        }
    });
    Arc::new(Stubbed {
        to,
        tls: SystemNet::with_roots(roots),
    })
}

const SEED: &str = r#"
INSERT INTO roles (id, name, permissions) VALUES (900, 'asker', '["media.read","requests.create"]');
UPDATE users SET "isAdmin" = false, "roleId" = 900 WHERE username = 'admin';
INSERT INTO libraries (id, name, "mediaTypes") VALUES (1, 'movies', '["movie"]');
INSERT INTO library_folders ("libraryId", path) VALUES (1, '/tmp/trakt-movies');
INSERT INTO library_user_access ("libraryId", "userId") SELECT 1, id FROM users;
INSERT INTO media (id, title, type, "libraryId") SELECT n, 'Movie ' || n, 'movie', 1 FROM generate_series(1, 4) n;
INSERT INTO media_external_ids ("mediaId", kind, provider, value)
  SELECT n, 'movie', 'tmdb', (600 + n)::text FROM generate_series(1, 4) n;
INSERT INTO editions (id, "mediaId", family) SELECT n, n, 'video' FROM generate_series(1, 4) n;
INSERT INTO items (id, "mediaId", "editionId") SELECT n, n, n FROM generate_series(1, 4) n;
INSERT INTO plugin_user_links ("pluginId", "userId") SELECT 'fliks.trakt', id FROM users;
"#;

struct Ctx {
    h: Harness,
    trakt: Arc<Mutex<Trakt>>,
    user: i32,
}

impl Ctx {
    /// The plugin with a client id and no secret, and a user linked by the device flow.
    async fn start(token_ttl: i64) -> Option<Ctx> {
        let trakt = Arc::new(Mutex::new(Trakt {
            token_ttl,
            ..Trakt::default()
        }));
        let net = stub(trakt.clone()).await;
        let mut s = Setup::from_crate(env!("CARGO_MANIFEST_DIR"));
        s.config = vec![("clientId".to_owned(), "id".to_owned())];
        s.tune = Some(Arc::new(move |c| c.net = net.clone()));
        let h = Harness::start(s).await?;
        sqlx::raw_sql(SEED).execute(&h.pool).await.unwrap();
        let user = sqlx::query_scalar("SELECT id FROM users WHERE username = 'admin'")
            .fetch_one(&h.pool)
            .await
            .unwrap();
        let c = Ctx { h, trakt, user };
        assert_eq!(
            c.post("/account/start", &json!({})).await["userCode"],
            "AB12"
        );
        assert_eq!(
            c.post("/account/poll", &json!({})).await["status"],
            "linked"
        );
        Some(c)
    }

    async fn post(&self, path: &str, body: &Value) -> Value {
        let r = self.h.proxy("POST", path, Some(body)).await;
        assert_eq!(
            r.status,
            200,
            "{path}: {}",
            String::from_utf8_lossy(&r.body)
        );
        serde_json::from_slice(&r.body).unwrap()
    }

    async fn reconcile(&self) {
        self.h.job("Reconcile", None).await.unwrap();
        let r = self.h.proxy("GET", "/account/status", None).await;
        let s: Value = serde_json::from_slice(&r.body).unwrap();
        assert!(s["syncedAt"].is_string(), "{s} {:?}", self.h.logs());
    }

    /// A play the user made in Fliks, past the delay of `watched-list`.
    async fn played(&self, item: i32, at_ms: i64) {
        sqlx::query(
            r#"INSERT INTO playback_history ("userId", "itemId", "playedAt", "createdAt")
               VALUES ($1, $2, to_timestamp($3::float8 / 1000), now() - interval '1 minute')"#,
        )
        .bind(self.user)
        .bind(item)
        .bind(at_ms)
        .execute(&self.h.pool)
        .await
        .unwrap();
    }

    async fn count(&self, sql: &'static str) -> i64 {
        sqlx::query_scalar(sql)
            .fetch_one(&self.h.pool)
            .await
            .unwrap()
    }

    fn live(&self, change: &str, tmdb: i32, position: f64, completed: bool) {
        let name = format!("playback.{change}");
        self.h.event(
            &name,
            &json!({"type": name, "userId": self.user, "sessionId": "s", "kind": "movie",
                "ids": [{"provider": "tmdb", "value": tmdb.to_string()}], "itemIds": [], "unit": null,
                "positionSeconds": position, "durationSeconds": 100.0, "completed": completed, "atMs": now_ms()}),
        );
    }

    fn writes(&self, prefix: &str) -> Vec<(String, Value)> {
        let t = self.trakt.lock().unwrap();
        let of = t.writes.iter().filter(|(p, _)| p.starts_with(prefix));
        of.cloned().collect()
    }

    fn trakt<R>(&self, f: impl FnOnce(&mut Trakt) -> R) -> R {
        f(&mut self.trakt.lock().unwrap())
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_play_ends_once_on_each_side_whether_the_live_call_or_the_job_sent_it() {
    let Some(c) = Ctx::start(7 * 86_400).await else {
        return;
    };
    c.reconcile().await;

    // Completed a moment ago: this run comes before the live call reached Trakt.
    c.played(1, now_ms()).await;
    c.reconcile().await;
    assert!(
        c.writes("/sync/history").is_empty(),
        "the live call has its time"
    );
    c.live("completed", 601, 95.0, true);
    until("the completion is scrobbled", MAX, async || {
        c.writes("/scrobble/stop").len() == 1
    })
    .await;
    c.reconcile().await;

    // Ten minutes later the run has pulled that play before: only reading Trakt again tells it is there.
    sqlx::query(r#"UPDATE playback_history SET "playedAt" = "playedAt" - interval '10 minutes'"#)
        .execute(&c.h.pool)
        .await
        .unwrap();
    // No live call for this one.
    c.played(2, now_ms() - 10 * MIN).await;
    c.reconcile().await;
    c.reconcile().await;
    let pushed = c.writes("/sync/history");
    assert_eq!(pushed.len(), 1, "{pushed:?}");
    assert_eq!(pushed[0].1["movies"][0]["ids"], json!({"tmdb": 602}));
    assert_eq!(c.trakt(|t| t.history.len()), 2);
    assert_eq!(c.count("SELECT count(*) FROM playback_history").await, 2);

    // Watched elsewhere: it lands in Fliks, and does not come back.
    c.trakt(|t| t.history.push(movie_row(&json!(603), now_ms())));
    c.reconcile().await;
    c.reconcile().await;
    let synced = "SELECT count(*) FROM playback_history WHERE \"itemId\" = 3 AND source = 'plugin:fliks.trakt'";
    assert_eq!(c.count(synced).await, 1);
    assert_eq!(c.trakt(|t| t.history.len()), 3);
    c.h.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn live_calls_settle_and_never_reopen_a_watched_title() {
    let Some(c) = Ctx::start(7 * 86_400).await else {
        return;
    };
    c.live("started", 601, 10.0, false);
    c.live("paused", 601, 20.0, false);
    until("one call goes out", MAX, async || {
        !c.writes("/scrobble").is_empty()
    })
    .await;
    let sent = c.writes("/scrobble");
    assert_eq!(
        sent,
        [(
            "/scrobble/pause".to_owned(),
            json!({"movie": {"ids": {"tmdb": 601}}, "progress": 20.0})
        )]
    );
    c.live("started", 601, 85.0, false);
    c.live("completed", 601, 90.0, true);
    c.live("paused", 601, 95.0, true);
    c.live("stopped", 601, 95.0, true);
    tokio::time::sleep(Duration::from_secs(6)).await;
    let last: Vec<String> = c
        .writes("/scrobble")
        .into_iter()
        .skip(1)
        .map(|w| w.0)
        .collect();
    assert_eq!(last, ["/scrobble/stop"]);
    c.h.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_expired_token_drops_the_live_call_and_keeps_the_link() {
    let Some(c) = Ctx::start(-10).await else {
        return;
    };
    c.live("completed", 601, 95.0, true);
    until("the call is dropped", MAX, async || {
        c.h.logs().iter().any(|l| l.contains("live play dropped"))
    })
    .await;
    assert!(c.writes("/scrobble").is_empty());
    let r = c.h.proxy("GET", "/account/status", None).await;
    let s: Value = serde_json::from_slice(&r.body).unwrap();
    assert_eq!(s["linked"], true);
    c.h.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn ratings_go_both_ways_and_the_watchlist_asks_only_when_told_to() {
    let Some(c) = Ctx::start(7 * 86_400).await else {
        return;
    };
    let old = rfc3339(now_ms() - 60 * MIN);
    let rated = |id: i32| json!({"type": "movie", "rating": 4, "rated_at": old, "movie": {"ids": {"tmdb": id}}});
    c.trakt(|t| {
        t.ratings = vec![rated(601), rated(602)];
        t.watchlist = (0..13)
            .map(|n| json!({"type": "movie", "movie": {"title": format!("W{n}"), "ids": {"tmdb": if n == 0 { 604 } else { 700 + n }}}}))
            .collect();
    });
    sqlx::query(
        r#"INSERT INTO user_ratings ("userId", "mediaId", rating, "ratedAt", "updatedAt")
           VALUES ($1, 1, 9, now(), now() - interval '1 minute')"#,
    )
    .bind(c.user)
    .execute(&c.h.pool)
    .await
    .unwrap();
    c.reconcile().await;
    let kept: Vec<(i32, i16, Option<String>)> =
        sqlx::query_as(r#"SELECT "mediaId", rating, source FROM user_ratings ORDER BY "mediaId""#)
            .fetch_all(&c.h.pool)
            .await
            .unwrap();
    assert_eq!(
        kept,
        [(1, 9, None), (2, 4, Some("plugin:fliks.trakt".to_owned()))]
    );
    let sent = c.writes("/sync/ratings");
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert_eq!(sent[0].1["movies"][0]["rating"], 9);

    let listed: Vec<i32> = sqlx::query_scalar(
        r#"SELECT i."itemId" FROM playlist_items i JOIN playlists p ON p.id = i."playlistId" WHERE p.name = 'Trakt watchlist'"#,
    )
    .fetch_all(&c.h.pool)
    .await
    .unwrap();
    assert_eq!(listed, [4]);
    let asked = "SELECT count(*) FROM requests";
    assert_eq!(c.count(asked).await, 0, "off by default");

    c.post("/account/options", &json!({"requestMissing": true}))
        .await;
    let r = c.h.proxy("GET", "/account/status", None).await;
    let s: Value = serde_json::from_slice(&r.body).unwrap();
    assert_eq!(s["options"], json!({"requestMissing": true}));
    sqlx::query(r#"UPDATE user_ratings SET rating = NULL, "ratedAt" = now(), rev = DEFAULT WHERE "mediaId" = 1"#)
        .execute(&c.h.pool)
        .await
        .unwrap();
    // `ratings-list` holds a change back for 5 seconds.
    tokio::time::sleep(Duration::from_secs(6)).await;
    c.reconcile().await;
    assert_eq!(c.count(asked).await, 10);
    assert_eq!(
        c.writes("/sync/ratings/remove")[0].1["movies"],
        json!([{"ids": {"tmdb": 601}}])
    );
    c.reconcile().await;
    assert_eq!(c.count(asked).await, 12);
    sqlx::query("DELETE FROM requests")
        .execute(&c.h.pool)
        .await
        .unwrap();
    c.reconcile().await;
    assert_eq!(c.count(asked).await, 0, "a title is asked for once");
    let r =
        c.h.proxy("POST", "/account/options", Some(&json!({"nope": true})))
            .await;
    assert_eq!(r.status, 400);
    c.h.finish().await;
}
