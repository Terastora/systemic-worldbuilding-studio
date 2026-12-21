-- Schema version 1: universe identity only. M0 data-model tables arrive with their M1 issues.
CREATE TABLE universe_meta (
  key   TEXT PRIMARY KEY,
  value TEXT NOT NULL
) STRICT;
