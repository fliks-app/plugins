CREATE TABLE links (
  "userId" integer PRIMARY KEY,
  "auth" jsonb NOT NULL DEFAULT '{}',
  "pushCursor" bigint NOT NULL DEFAULT 0,
  "pullCursor" text,
  "syncedAt" text,
  "count" bigint NOT NULL DEFAULT 0,
  "lastError" text
);

CREATE TABLE pending (
  "userId" integer PRIMARY KEY,
  "deviceCode" text,
  "expiresAtMs" bigint NOT NULL
);
