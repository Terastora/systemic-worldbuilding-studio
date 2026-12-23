# Easier relationships

What it is for: adding a relationship should feel like finishing a sentence, and a new kind should come out of that sentence. The look stays that of `2026-12-23-relationships-screens.html` (A, with bars). The core needs nothing new: a kind is saved with `save_relationship_type`, then the relationship with `add_relationship`.

## Adding, on the entry's page

`Maud of Vail  [how?]  [who?]` stands at the end of the section while the entry is edited. There is no button to press first.

- **How?** finds phrases: each typed word must begin a word of either wording, of the kind's name or of its words by a field. With nothing typed: up to five used last or most, then the rest by who they are with. Ready-made kinds that fit what is typed follow (or a few, if nothing fits this entry), then *Make a new kind: “…”*.
- **Who?** finds entries, with picture and type, and offers a new entry.
- Either first. A person narrows the phrases to those that fit both types, a phrase narrows the people. The second choice saves. Enter chooses and goes on; afterwards the line is empty again, with the cursor in *how?*, and *Added: …* offers **Dates and details**.
- **A new kind** asks one more thing, under the line: `Edda [how?] Maud of Vail`, with a greyed suggestion (Tab, the right arrow or a click takes it; on a kind's page Tab only goes on) and *the same both ways*. Two equal wordings mean the same. Name from the wording, any type, no rules. *Set more about this kind* follows in the *Added* line. If the relationship is refused after the kind was made, that is said, and trying again uses the kind that is there.
- Escape closes the list, then empties the line.
- An entry dragged from the folders onto the section starts the line with that entry.

## A relationship's details

- **How strong is it?** Faint, Weak, Steady, Strong, Unbreakable: 1 to 5 in the column that held any number. Pressing the chosen one clears it. Another number that is already there is kept and shown as such until it is replaced or cleared. On the page: the word with five small marks.
- **How do things stand?** (the state), with the states already used on the page to press. The canon status says what it means. Source and notes are quiet buttons until used. The help for dates shows only while a date is written.

## A kind's page

1. A new one begins with ready-made kinds in eight groups, as sentences, and *Start from nothing*. One press gives a draft. What the universe has already (the same wording either way, “is the” aside) is left out.
2. Then what is needed: the sentence, both ways, between two real entries of the types; the same both ways or not; who it can be between. The name follows the wording until it is changed.
3. Folded, each with a line saying what is set: *Once it has ended*, *Rules*, *Words that depend on the entry*, *What it records*. They are open where a saved kind has something set.
4. A new kind is saved with one press. A change to a saved one is reviewed first, as before.
5. *Make a similar kind* in the right-click menu copies everything but the uses.

## The ready-made kinds

They are data in `readyKinds.ts`; nothing reaches a universe unless chosen. All allow any type.

| Group | Reads | The other way | Rules |
| --- | --- | --- | --- |
| Family | is the parent of | is the child of | no circles, at most two parents |
| | is married to | same | both exist while it lasts |
| | is the sibling of | same | |
| | is the ancestor of | is descended from | no circles |
| | is the heir of | will be succeeded by | |
| Power and allegiance | rules | is ruled by | the ruler exists while it lasts |
| | is sworn to | commands the loyalty of | no circles |
| | commands | is commanded by | no circles |
| | is allied with | same | |
| Conflict | is at war with | same | |
| | is the rival of | same | |
| | hunts | is hunted by | |
| | betrayed | was betrayed by | |
| Belonging | is a member of | includes | |
| | leads | is led by | |
| | founded | was founded by | |
| | owns | is owned by | |
| Places | lies in | contains | no circles |
| | lives in | is home to | |
| | was born in | is the birthplace of | at most one birthplace |
| | borders | same | |
| Knowledge and secrets | knows the secret of | has a secret known to | |
| | is the teacher of | is the pupil of | |
| | spies on | is spied on by | |
| | wrote | was written by | |
| Trade and debts | owes a debt to | is owed a debt by | |
| | trades with | same | |
| | pays tribute to | takes tribute from | |
| | works for | employs | |
| Faith and magic | worships | is worshipped by | |
| | is blessed by | has blessed | |
| | is cursed by | has cursed | |
| | guards | is guarded by | |
| | draws power from | gives power to | |

Suggestions for the other side and the past form are guesses for English (`kindWords.ts`): the ready-made pairs first, then nouns and verbs. Without a good guess nothing is offered.
