-- Schema v3 (#9): permanent deletion looks up everything that still refers to an entity. These columns
-- are mostly empty, so the indexes are partial and stay small.
CREATE INDEX entity_version_perspective_idx ON entity_version(perspective_id) WHERE perspective_id IS NOT NULL;
CREATE INDEX assertion_perspective_idx ON assertion(perspective_id) WHERE perspective_id IS NOT NULL;
CREATE INDEX relationship_perspective_idx ON relationship(perspective_id) WHERE perspective_id IS NOT NULL;
CREATE INDEX entity_superseded_by_idx ON entity(superseded_by) WHERE superseded_by IS NOT NULL;
