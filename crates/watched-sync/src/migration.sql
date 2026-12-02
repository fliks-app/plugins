CREATE TABLE links (
  "userId" integer PRIMARY KEY,
  "auth" jsonb NOT NULL DEFAULT '{}',
  "account" text,
  "pushCursor" bigint NOT NULL DEFAULT 0,
  "pullCursor" text,
  "pullResume" text,
  "syncedAt" text,
  "count" bigint NOT NULL DEFAULT 0,
  "lastError" text,
  "linkedAtMs" bigint NOT NULL DEFAULT (extract(epoch FROM now()) * 1000)::bigint
);

CREATE TABLE pending (
  "userId" integer PRIMARY KEY,
  "deviceCode" text,
  "expiresAtMs" bigint NOT NULL
);

CREATE TABLE cursors (
  "userId" integer NOT NULL,
  "account" text NOT NULL,
  "pushCursor" bigint NOT NULL,
  PRIMARY KEY ("userId", "account")
);
