//! Timeline resolution: the one place that decides which version of a record is visible in a timeline.
//! Rules (docs/architecture/data-model.md, "Resolution rule"):
//! 1. Walk the timeline chain upward from the requested timeline `:tl`.
//! 2. Each logical record resolves to its row in the nearest timeline that has one.
//! 3. A tombstone hides the record.
//! 4. A row inherited from an ancestor is visible only if it may have started before the divergence
//!    cutoff (`start_lo < cutoff`; the cutoff is the smallest divergence point on the way down). One whose dates are damaged has no time to compare.
//! 5. Inherited facts keep their recorded end dates.
//! 6. If the nearest version starts after the cutoff it is not visible, and older versions do not reappear.
//! 7. A relationship is visible only if both participants resolve in the timeline.

/// The record families that have one row per timeline version.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fact {
    Entity,
    Relationship,
    Assertion,
}

/// SQL selecting the rows of `fact`'s table visible in timeline `:tl`, all columns, aliased so that
/// `extra` can filter on `x` (for example `"x.entity_id = :id"`). Bind `:tl` and any parameters of `extra`.
pub fn resolved(fact: Fact, extra: &str) -> String {
    match fact {
        Fact::Entity => visible("entity_version", "entity_id", "exists_from_lo", extra),
        Fact::Assertion => visible("assertion", "lineage_id", "valid_from_lo", extra),
        // Rule 7. Correlated EXISTS: the cost is per relationship row, not per world.
        Fact::Relationship => format!(
            "SELECT r.* FROM ({}) r
WHERE EXISTS ({})
  AND EXISTS ({})",
            versions(extra),
            resolved(Fact::Entity, "x.entity_id = r.source_id"),
            resolved(Fact::Entity, "x.entity_id = r.target_id"),
        ),
    }
}

/// The relationships whose `end` ("source_id" or "target_id") is among entries known to be visible: `extra` must
/// make sure of that. Only the entry at the other end is looked up, which is most of the cost.
pub(crate) fn resolved_from(end: &str, extra: &str) -> String {
    let other = match end {
        "source_id" => "target_id",
        _ => "source_id",
    };
    format!(
        "SELECT r.* FROM ({}) r WHERE EXISTS ({})",
        versions(extra),
        resolved(Fact::Entity, &format!("x.entity_id = r.{other}")),
    )
}

/// The relationships of a timeline by rules 1 to 6 alone: some may lead to entries that aren't in it.
pub(crate) fn versions(extra: &str) -> String {
    visible("relationship", "lineage_id", "valid_from_lo", extra)
}

/// Rules 1-6 for one table (`chain_*` aliases are reserved; the plan guard exempts only them). `key` is the logical id; `start` the lower bound of the earliest start.
fn visible(table: &str, key: &str, start: &str, extra: &str) -> String {
    let of = start.trim_end_matches("_from_lo");
    format!(
        "WITH RECURSIVE chain(id, depth, cutoff) AS (
  SELECT id, 0, NULL FROM timeline WHERE id = :tl
  UNION ALL
  SELECT chain_t.parent_id, chain_c.depth + 1,
         min(coalesce(chain_c.cutoff, chain_t.diverges_at), chain_t.diverges_at)
  FROM chain chain_c CROSS JOIN timeline chain_t ON chain_t.id = chain_c.id  -- chain stays the outer loop
  WHERE chain_t.parent_id IS NOT NULL AND chain_c.depth < 64
)
SELECT x.* FROM {table} x JOIN chain chain_c ON x.timeline_id = chain_c.id
WHERE ({extra})
  AND NOT EXISTS (SELECT 1 FROM {table} o JOIN chain chain_c2 ON o.timeline_id = chain_c2.id
                  WHERE o.{key} = x.{key} AND chain_c2.depth < chain_c.depth)
  AND x.tombstone = 0
  AND (chain_c.cutoff IS NULL OR (x.{start} < chain_c.cutoff
       AND typeof(x.{start}) || typeof(x.{of}_from_hi) || typeof(x.{of}_to_lo) || typeof(x.{of}_to_hi) = 'integerintegerintegerinteger'))"
    )
}

#[cfg(test)]
mod plans;
#[cfg(test)]
mod tests;
