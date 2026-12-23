import type { RelationshipType } from "./bindings/RelationshipType";

/** A kind with nothing set, not yet saved. */
export const blankKind: RelationshipType = {
  id: "", key: "", name: "", forward_label: "", inverse_label: "", wording: { forward_past: "", inverse_past: "", by_field: null },
  directed: true, acyclic: false, source_must_exist: false, target_must_exist: false, allowed_source_types: [], allowed_target_types: [],
  max_sources: null, max_targets: null, fields: [], used: 0,
};

/** `past`: once it has ended; not given for what doesn't end. */
type Ready = { name: string; reads: [string] | [string, string]; past?: [string] | [string, string]; rules?: Partial<RelationshipType> };

/** Offered for a new kind; nothing of it is in a universe unless chosen. One wording: the same both ways. */
const groups: { name: string; kinds: Ready[] }[] = [
  { name: "Family", kinds: [
    { name: "Parent", reads: ["is the parent of", "is the child of"], rules: { acyclic: true, max_sources: 2 } },
    { name: "Marriage", reads: ["is married to"], past: ["was married to"], rules: { source_must_exist: true, target_must_exist: true } },
    { name: "Sibling", reads: ["is the sibling of"] },
    { name: "Ancestor", reads: ["is the ancestor of", "is descended from"], rules: { acyclic: true } },
    { name: "Heir", reads: ["is the heir of", "will be succeeded by"], past: ["was the heir of", "was succeeded by"] },
  ] },
  { name: "Power and allegiance", kinds: [
    { name: "Rule", reads: ["rules", "is ruled by"], past: ["ruled", "was ruled by"], rules: { source_must_exist: true } },
    { name: "Oath", reads: ["is sworn to", "commands the loyalty of"], past: ["was sworn to", "commanded the loyalty of"], rules: { acyclic: true } },
    { name: "Command", reads: ["commands", "is commanded by"], past: ["commanded", "was commanded by"], rules: { acyclic: true } },
    { name: "Alliance", reads: ["is allied with"], past: ["was allied with"] },
  ] },
  { name: "Conflict", kinds: [
    { name: "War", reads: ["is at war with"], past: ["was at war with"] },
    { name: "Rivalry", reads: ["is the rival of"], past: ["was the rival of"] },
    { name: "Hunt", reads: ["hunts", "is hunted by"], past: ["hunted", "was hunted by"] },
    { name: "Betrayal", reads: ["betrayed", "was betrayed by"] },
  ] },
  { name: "Belonging", kinds: [
    { name: "Membership", reads: ["is a member of", "includes"], past: ["was a member of", "included"] },
    { name: "Leadership", reads: ["leads", "is led by"], past: ["led", "was led by"] },
    { name: "Founding", reads: ["founded", "was founded by"] },
    { name: "Ownership", reads: ["owns", "is owned by"], past: ["owned", "was owned by"] },
  ] },
  { name: "Places", kinds: [
    { name: "Location", reads: ["lies in", "contains"], past: ["lay in", "contained"], rules: { acyclic: true } },
    { name: "Home", reads: ["lives in", "is home to"], past: ["lived in", "was home to"] },
    { name: "Birthplace", reads: ["was born in", "is the birthplace of"], rules: { max_targets: 1 } },
    { name: "Border", reads: ["borders"], past: ["bordered"] },
  ] },
  { name: "Knowledge and secrets", kinds: [
    { name: "Secret", reads: ["knows the secret of", "has a secret known to"], past: ["knew the secret of", "had a secret known to"] },
    { name: "Teaching", reads: ["is the teacher of", "is the pupil of"], past: ["was the teacher of", "was the pupil of"] },
    { name: "Spying", reads: ["spies on", "is spied on by"], past: ["spied on", "was spied on by"] },
    { name: "Authorship", reads: ["wrote", "was written by"] },
  ] },
  { name: "Trade and debts", kinds: [
    { name: "Debt", reads: ["owes a debt to", "is owed a debt by"], past: ["owed a debt to", "was owed a debt by"] },
    { name: "Trade", reads: ["trades with"], past: ["traded with"] },
    { name: "Tribute", reads: ["pays tribute to", "takes tribute from"], past: ["paid tribute to", "took tribute from"] },
    { name: "Work", reads: ["works for", "employs"], past: ["worked for", "employed"] },
  ] },
  { name: "Faith and magic", kinds: [
    { name: "Worship", reads: ["worships", "is worshipped by"], past: ["worshipped", "was worshipped by"] },
    { name: "Blessing", reads: ["is blessed by", "has blessed"], past: ["was blessed by", "had blessed"] },
    { name: "Curse", reads: ["is cursed by", "has cursed"], past: ["was cursed by", "had cursed"] },
    { name: "Guard", reads: ["guards", "is guarded by"], past: ["guarded", "was guarded by"] },
    { name: "Source of power", reads: ["draws power from", "gives power to"], past: ["drew power from", "gave power to"] },
  ] },
];

const draft = ({ name, reads: [forward, inverse = forward], past = [""], rules }: Ready): RelationshipType => ({
  ...blankKind, name, forward_label: forward, inverse_label: inverse, directed: inverse !== forward,
  wording: { forward_past: past[0], inverse_past: past[1] ?? past[0], by_field: null }, ...rules,
});
export const readyKinds = groups.map((g) => ({ name: g.name, kinds: g.kinds.map(draft) }));

/** A wording without what may stand before it: “is the parent of” and “Parent of” are one. */
export const bare = (words: string) => words.trim().toLowerCase().replace(/\s+/g, " ").replace(/^(is|are|was) /, "").replace(/^(the|an?) /, "");

/** The ready-made kinds that none of `kinds` reads like, either way. */
export function readyFor(kinds: RelationshipType[]) {
  const there = new Set(kinds.flatMap((k) => [bare(k.forward_label), bare(k.inverse_label)]));
  return readyKinds.map((g) => ({ ...g, kinds: g.kinds.filter((k) => !there.has(bare(k.forward_label)) && !there.has(bare(k.inverse_label))) })).filter((g) => g.kinds.length);
}
