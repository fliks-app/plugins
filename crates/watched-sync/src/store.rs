//! The SQL of `links`, `pending` and `cursors`.
use crate::R;
use fliks_plugin_sdk::db;
use serde_json::Value;

pub struct Link {
    pub user: u32,
    pub auth: Value,
    pub account: Option<String>,
    pub push_cursor: u64,
    pub pull_cursor: Option<String>,
    pub pull_resume: Option<String>,
    pub linked_at_ms: i64,
    pub state: Value,
}

fn e(err: db::DbError) -> String {
    format!("{}: {}", err.code, err.message)
}

fn id(user: u32) -> db::Param {
    i64::from(user).into()
}

pub fn migrate(m: &[(&str, &str)]) -> R<()> {
    db::migrate(m).map(|_| ()).map_err(e)
}

fn json_of(text: Option<String>) -> Value {
    text.and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

/// Every row; a row whose `auth` is empty was unlinked by the service and awaits a new link.
pub fn all() -> R<Vec<Link>> {
    let r = db::query(
        r#"SELECT "userId", "auth"::text AS "auth", "account", "pushCursor", "pullCursor", "pullResume", "linkedAtMs",
                  "state"::text AS "state"
           FROM "links""#,
        &[],
    )
    .map_err(e)?;
    Ok((0..r.len())
        .filter_map(|i| {
            Some(Link {
                user: u32::try_from(r.int(i, "userId")?).ok()?,
                auth: json_of(r.text(i, "auth")),
                account: r.text(i, "account"),
                push_cursor: r
                    .int(i, "pushCursor")
                    .and_then(|v| u64::try_from(v).ok())
                    .unwrap_or(0),
                pull_cursor: r.text(i, "pullCursor"),
                pull_resume: r.text(i, "pullResume"),
                linked_at_ms: r.int(i, "linkedAtMs").unwrap_or(0),
                state: json_of(r.text(i, "state")),
            })
        })
        .collect())
}

pub fn get(user: u32) -> R<Option<Link>> {
    Ok(all()?.into_iter().find(|l| l.user == user))
}

pub fn has_auth(l: &Link) -> bool {
    l.auth.as_object().is_some_and(|o| !o.is_empty())
}

/// The credentials of a user who has a usable link.
pub fn link_auth(user: u32) -> R<Option<Value>> {
    Ok(get(user)?.filter(has_auth).map(|l| l.auth))
}

/// Replaces the top-level keys of `patch` in the user's state, the others kept.
pub fn patch_state(user: u32, patch: &Value) -> R<()> {
    db::execute(
        r#"UPDATE "links" SET "state" = "state" || $2::jsonb WHERE "userId" = $1"#,
        &[id(user), patch.to_string().into()],
    )
    .map_err(e)?;
    Ok(())
}

pub fn set_options(user: u32, set: &Value) -> R<()> {
    db::execute(
        r#"UPDATE "links" SET "state" = "state"
             || jsonb_build_object('options', COALESCE("state"->'options', '{}') || $2::jsonb)
           WHERE "userId" = $1"#,
        &[id(user), set.to_string().into()],
    )
    .map_err(e)?;
    Ok(())
}

pub struct Status {
    pub synced_at: Option<String>,
    pub count: i64,
    pub state: Value,
}

/// `None` when the user has no usable link.
pub fn status(user: u32) -> R<Option<Status>> {
    let r = db::query(
        r#"SELECT "syncedAt", "count", "state"::text AS "state" FROM "links" WHERE "userId" = $1 AND "auth" <> '{}'::jsonb"#,
        &[id(user)],
    )
    .map_err(e)?;
    Ok((!r.is_empty()).then(|| Status {
        synced_at: r.text(0, "syncedAt"),
        count: r.int(0, "count").unwrap_or(0),
        state: json_of(r.text(0, "state")),
    }))
}

/// A fresh link restarts the pull and the push; `set_account` restores a known push cursor.
pub fn link(user: u32, auth: &Value) -> R<()> {
    db::execute(
        r#"INSERT INTO "links" ("userId", "auth") VALUES ($1, $2::jsonb)
           ON CONFLICT ("userId") DO UPDATE SET "auth" = EXCLUDED."auth", "account" = NULL,
             "pushCursor" = 0, "pullCursor" = NULL, "pullResume" = NULL, "syncedAt" = NULL,
             "count" = 0, "lastError" = NULL, "state" = "links"."state" - 'cursors',
             "linkedAtMs" = (extract(epoch FROM now()) * 1000)::bigint"#,
        &[id(user), auth.to_string().into()],
    )
    .map_err(e)?;
    Ok(())
}

pub fn set_auth(user: u32, auth: &Value) -> R<()> {
    db::execute(
        r#"UPDATE "links" SET "auth" = $2::jsonb WHERE "userId" = $1"#,
        &[id(user), auth.to_string().into()],
    )
    .map_err(e)?;
    Ok(())
}

/// Binds the link to the service account and takes the push cursor that account already reached.
pub fn set_account(user: u32, account: &str) -> R<()> {
    db::execute(
        r#"UPDATE "links" SET "account" = $2, "pushCursor" = GREATEST("pushCursor",
             COALESCE((SELECT "pushCursor" FROM "cursors" WHERE "userId" = $1 AND "account" = $2), 0))
           WHERE "userId" = $1"#,
        &[id(user), account.into()],
    )
    .map_err(e)?;
    Ok(())
}

pub fn set_push_cursor(link: &Link, cursor: u64, added: i64) -> R<()> {
    let c = i64::try_from(cursor).unwrap_or(i64::MAX);
    db::execute(
        r#"UPDATE "links" SET "pushCursor" = $2, "count" = "count" + $3 WHERE "userId" = $1"#,
        &[id(link.user), c.into(), added.into()],
    )
    .map_err(e)?;
    if let Some(a) = &link.account {
        db::execute(
            r#"INSERT INTO "cursors" ("userId", "account", "pushCursor") VALUES ($1, $2, $3)
               ON CONFLICT ("userId", "account") DO UPDATE SET "pushCursor" = EXCLUDED."pushCursor""#,
            &[id(link.user), a.as_str().into(), c.into()],
        )
        .map_err(e)?;
    }
    Ok(())
}

/// A page was applied: the point to resume from after a failure.
pub fn set_pull_progress(user: u32, resume: Option<&str>, added: i64) -> R<()> {
    db::execute(
        r#"UPDATE "links" SET "pullResume" = COALESCE($2, "pullResume"), "count" = "count" + $3
           WHERE "userId" = $1"#,
        &[id(user), resume.map(str::to_owned).into(), added.into()],
    )
    .map_err(e)?;
    Ok(())
}

pub fn set_pull_done(user: u32, cursor: Option<&str>) -> R<()> {
    db::execute(
        r#"UPDATE "links" SET "pullCursor" = COALESCE($2, "pullCursor"), "pullResume" = NULL
           WHERE "userId" = $1"#,
        &[id(user), cursor.map(str::to_owned).into()],
    )
    .map_err(e)?;
    Ok(())
}

pub fn set_result(user: u32, error: Option<&str>) -> R<()> {
    db::execute(
        r#"UPDATE "links" SET "syncedAt" = CASE WHEN $2::text IS NULL THEN $3 ELSE "syncedAt" END,
             "lastError" = $2 WHERE "userId" = $1"#,
        &[
            id(user),
            error.map(str::to_owned).into(),
            fliks_plugin_sdk::time::now_rfc3339().into(),
        ],
    )
    .map_err(e)?;
    Ok(())
}

/// The service refused the credentials: the user must link again.
pub fn clear_auth(user: u32) -> R<()> {
    set_auth(user, &Value::Object(Default::default()))?;
    db::execute(
        r#"UPDATE "links" SET "lastError" = 'unauthorized' WHERE "userId" = $1"#,
        &[id(user)],
    )
    .map_err(e)?;
    Ok(())
}

/// Drops the tokens and the codes; `cursors` stays, it holds no secret.
pub fn unlink(user: u32) -> R<()> {
    for t in ["links", "pending"] {
        db::execute(
            &format!(r#"DELETE FROM "{t}" WHERE "userId" = $1"#),
            &[id(user)],
        )
        .map_err(e)?;
    }
    Ok(())
}

pub fn set_pending(user: u32, code: &str, expires_at_ms: i64) -> R<()> {
    db::execute(
        r#"INSERT INTO "pending" ("userId", "deviceCode", "expiresAtMs") VALUES ($1, $2, $3)
           ON CONFLICT ("userId") DO UPDATE SET "deviceCode" = EXCLUDED."deviceCode",
             "expiresAtMs" = EXCLUDED."expiresAtMs""#,
        &[id(user), code.into(), expires_at_ms.into()],
    )
    .map_err(e)?;
    Ok(())
}

/// The device code of a start that has not expired.
pub fn pending(user: u32, now_ms: i64) -> R<Option<String>> {
    let r = db::query(
        r#"SELECT "deviceCode" FROM "pending" WHERE "userId" = $1 AND "expiresAtMs" > $2"#,
        &[id(user), now_ms.into()],
    )
    .map_err(e)?;
    Ok(r.text(0, "deviceCode"))
}

pub fn clear_pending(user: u32) -> R<()> {
    db::execute(r#"DELETE FROM "pending" WHERE "userId" = $1"#, &[id(user)]).map_err(e)?;
    Ok(())
}

/// Codes of starts nobody finished.
pub fn purge_pending(now_ms: i64) -> R<()> {
    db::execute(
        r#"DELETE FROM "pending" WHERE "expiresAtMs" <= $1"#,
        &[now_ms.into()],
    )
    .map_err(e)?;
    Ok(())
}
