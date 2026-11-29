//! The SQL of `links` and `pending`.
use crate::R;
use fliks_plugin_sdk::db;
use serde_json::Value;

pub struct Link {
    pub auth: Value,
    pub push_cursor: u64,
    pub pull_cursor: Option<String>,
}

fn e(err: db::DbError) -> String {
    format!("{}: {}", err.code, err.message)
}

pub fn migrate(m: &[(&str, &str)]) -> R<()> {
    db::migrate(m).map(|_| ()).map_err(e)
}

pub fn get(user: u32) -> R<Option<Link>> {
    let r = db::query(
        r#"SELECT "auth"::text AS "auth", "pushCursor", "pullCursor" FROM "links" WHERE "userId" = $1"#,
        &[i64::from(user).into()],
    )
    .map_err(e)?;
    if r.is_empty() {
        return Ok(None);
    }
    Ok(Some(Link {
        auth: r
            .text(0, "auth")
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default(),
        push_cursor: r
            .int(0, "pushCursor")
            .and_then(|v| u64::try_from(v).ok())
            .unwrap_or(0),
        pull_cursor: r.text(0, "pullCursor"),
    }))
}

pub struct Status {
    pub synced_at: Option<String>,
    pub count: i64,
}

pub fn status(user: u32) -> R<Option<Status>> {
    let r = db::query(
        r#"SELECT "syncedAt", "count" FROM "links" WHERE "userId" = $1"#,
        &[i64::from(user).into()],
    )
    .map_err(e)?;
    Ok((!r.is_empty()).then(|| Status {
        synced_at: r.text(0, "syncedAt"),
        count: r.int(0, "count").unwrap_or(0),
    }))
}

/// A fresh link restarts both cursors: the whole history syncs.
pub fn link(user: u32, auth: &Value) -> R<()> {
    db::execute(
        r#"INSERT INTO "links" ("userId", "auth") VALUES ($1, $2::jsonb)
           ON CONFLICT ("userId") DO UPDATE SET "auth" = EXCLUDED."auth", "pushCursor" = 0,
             "pullCursor" = NULL, "syncedAt" = NULL, "count" = 0, "lastError" = NULL"#,
        &[i64::from(user).into(), auth.to_string().into()],
    )
    .map_err(e)?;
    Ok(())
}

pub fn set_auth(user: u32, auth: &Value) -> R<()> {
    db::execute(
        r#"UPDATE "links" SET "auth" = $2::jsonb WHERE "userId" = $1"#,
        &[i64::from(user).into(), auth.to_string().into()],
    )
    .map_err(e)?;
    Ok(())
}

pub fn set_push_cursor(user: u32, cursor: u64, added: i64) -> R<()> {
    db::execute(
        r#"UPDATE "links" SET "pushCursor" = $2, "count" = "count" + $3 WHERE "userId" = $1"#,
        &[
            i64::from(user).into(),
            i64::try_from(cursor).unwrap_or(i64::MAX).into(),
            added.into(),
        ],
    )
    .map_err(e)?;
    Ok(())
}

pub fn set_pull_cursor(user: u32, cursor: Option<&str>, added: i64) -> R<()> {
    db::execute(
        r#"UPDATE "links" SET "pullCursor" = COALESCE($2, "pullCursor"), "count" = "count" + $3
           WHERE "userId" = $1"#,
        &[
            i64::from(user).into(),
            cursor.map(str::to_owned).into(),
            added.into(),
        ],
    )
    .map_err(e)?;
    Ok(())
}

pub fn set_result(user: u32, error: Option<&str>) -> R<()> {
    db::execute(
        r#"UPDATE "links" SET "syncedAt" = CASE WHEN $2 IS NULL THEN $3 ELSE "syncedAt" END,
             "lastError" = $2 WHERE "userId" = $1"#,
        &[
            i64::from(user).into(),
            error.map(str::to_owned).into(),
            fliks_plugin_sdk::time::now_rfc3339().into(),
        ],
    )
    .map_err(e)?;
    Ok(())
}

pub fn unlink(user: u32) -> R<()> {
    for t in ["links", "pending"] {
        db::execute(
            &format!(r#"DELETE FROM "{t}" WHERE "userId" = $1"#),
            &[i64::from(user).into()],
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
        &[i64::from(user).into(), code.into(), expires_at_ms.into()],
    )
    .map_err(e)?;
    Ok(())
}

/// The device code of a start that has not expired.
pub fn pending(user: u32, now_ms: i64) -> R<Option<String>> {
    let r = db::query(
        r#"SELECT "deviceCode" FROM "pending" WHERE "userId" = $1 AND "expiresAtMs" > $2"#,
        &[i64::from(user).into(), now_ms.into()],
    )
    .map_err(e)?;
    Ok(r.text(0, "deviceCode"))
}

pub fn clear_pending(user: u32) -> R<()> {
    db::execute(
        r#"DELETE FROM "pending" WHERE "userId" = $1"#,
        &[i64::from(user).into()],
    )
    .map_err(e)?;
    Ok(())
}
