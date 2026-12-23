import { bare, readyKinds } from "./readyKinds";

// Guesses about English wordings, only ever offered. Empty: no good guess.

/** Verbs whose past isn't made with -ed: past and participle. */
const irregular: Record<string, [string, string]> = {
  bears: ["bore", "borne"], binds: ["bound", "bound"], breaks: ["broke", "broken"], builds: ["built", "built"], buys: ["bought", "bought"], comes: ["came", "come"],
  draws: ["drew", "drawn"], feeds: ["fed", "fed"], fights: ["fought", "fought"], finds: ["found", "found"], gives: ["gave", "given"], goes: ["went", "gone"], has: ["had", "had"],
  hides: ["hid", "hidden"], holds: ["held", "held"], is: ["was", "been"], keeps: ["kept", "kept"], knows: ["knew", "known"], leads: ["led", "led"], leaves: ["left", "left"],
  lies: ["lay", "lain"], loses: ["lost", "lost"], makes: ["made", "made"], pays: ["paid", "paid"], sees: ["saw", "seen"], seeks: ["sought", "sought"], sells: ["sold", "sold"],
  sends: ["sent", "sent"], slays: ["slew", "slain"], speaks: ["spoke", "spoken"], stands: ["stood", "stood"], steals: ["stole", "stolen"], swears: ["swore", "sworn"],
  takes: ["took", "taken"], teaches: ["taught", "taught"], tells: ["told", "told"], thinks: ["thought", "thought"], wears: ["wore", "worn"], wins: ["won", "won"],
  worships: ["worshipped", "worshipped"], writes: ["wrote", "written"],
};
const isVerb = (word: string) => /[^s]s$/.test(word) && word.length > 2;
function pastOfVerb(verb: string): [string, string] {
  if (irregular[verb]) return irregular[verb];
  const root = verb.replace(/ies$/, "y").replace(/(ss|x|z|ch|sh)es$/, "$1").replace(/([^s])s$/, "$1");
  // A short verb doubles its last letter: robs, plans.
  const past = root.endsWith("e") ? `${root}d` : /[^aeiou]y$/.test(root) ? `${root.slice(0, -1)}ied` : /^[^aeiou]+[aeiou][bdgmnprt]$/.test(root) ? `${root}${root.at(-1)}ed` : `${root}ed`;
  return [past, past];
}

/** Who stands on the other side of whom, in “the … of”. */
const pairs: [string, string][] = [
  ["father", "child"], ["mother", "child"], ["husband", "wife"], ["master", "servant"], ["mentor", "apprentice"], ["liege", "vassal"], ["creator", "creation"], ["captor", "prisoner"], ["patron", "client"],
  ["uncle", "niece or nephew"], ["aunt", "niece or nephew"], ["grandparent", "grandchild"], ["owner", "property"], ["guardian", "ward"], ["predecessor", "successor"], ["leader", "follower"],
];
const mutual = /^(friend|enemy|rival|ally|brother or sister|sibling|twin|cousin|spouse|partner|neighbour|neighbor|lover|companion|equal)$/;

/** How a relationship that reads `words` one way may read the other way. */
export function otherWay(words: string): string {
  const text = words.trim().replace(/\s+/g, " ").toLowerCase();
  if (!text) return "";
  for (const k of readyKinds.flatMap((g) => g.kinds)) {
    if (bare(k.forward_label) === bare(text)) return k.inverse_label;
    if (bare(k.inverse_label) === bare(text)) return k.forward_label;
  }
  const [, lead, noun] = /^((?:is )?(?:the |an? )?)(.+) of$/.exec(text) ?? [];
  if (noun) {
    if (mutual.test(noun)) return text;
    for (const [a, b] of pairs) if (noun === a || noun === b) return `${lead.replace(/an? $/, "the ")}${noun === a ? b : a} of`;
  }
  if (/ with$/.test(text)) return text;
  const [verb, ...rest] = text.split(" ");
  if (noun && lead.startsWith("is ")) return `has as ${/an? $/.exec(lead)?.[0] ?? ""}${noun}`;
  if (!isVerb(verb) || verb === "is" || verb === "has") return "";
  if (!rest.length) return `is ${pastOfVerb(verb)[1]} by`;
  return /^(an?|the) \S+ to$/.test(rest.join(" ")) ? `is ${pastOfVerb(verb)[1]} ${rest.slice(0, -1).join(" ")} by` : "";
}

/** The past form of a wording: “was the parent of”, “ruled”. */
export function pastOf(words: string): string {
  const [verb, ...rest] = words.trim().replace(/\s+/g, " ").split(" ");
  const low = verb.toLowerCase();
  if (isVerb(low) || low === "is") return [pastOfVerb(low)[0], ...rest].join(" ");
  // “ruled by”, “liege of”: nothing is said to be in the present.
  return /^\S+ (of|by|to)$/.test([low, ...rest].join(" ")) ? `was ${[verb, ...rest].join(" ")}` : "";
}

/** A kind's name from its wording: “is the parent of” gives “Parent”. */
export function nameOf(words: string): string {
  const text = words.trim().replace(/\s+/g, " ");
  const inner = text.replace(/^(is|are|was) /i, "").replace(/^(the|an?) /i, "");
  const cut = inner.replace(/ (of|to|by|with|in|at|from|for|on)$/i, "");
  const name = cut !== inner && (inner !== text || cut.includes(" ")) ? cut : inner;
  return name.charAt(0).toUpperCase() + name.slice(1);
}
