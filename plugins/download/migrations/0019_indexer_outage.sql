ALTER TABLE "indexer_throttle"
  ADD COLUMN "outageCount" integer NOT NULL DEFAULT 0,
  ADD COLUMN "outageAt"    timestamptz;
