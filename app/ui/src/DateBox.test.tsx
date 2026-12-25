import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import axe from "axe-core";
import { useState } from "react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { DateLook } from "./bindings/DateLook";
import DateBox from "./DateBox";
import "./testing";

// How a date is understood is said under its box while it is typed (#25, step 3).
const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...a: unknown[]) => invoke(...a) }));

const look = (line: string, more: Partial<DateLook> = {}): DateLook => ({ line, read: true, offers: [], anew: null, lasted: null, ...more });
let answers: Record<string, DateLook | Promise<DateLook>>;
let changes: unknown[];
beforeEach(() => {
  vi.useFakeTimers();
  changes = [];
  answers = {
    "412": look("Some time in 412 AF"),
    "3 Frostfal 412": look("No month or era here is called “Frostfal”.", { read: false, offers: ["3 Frostfall 412"] }),
    "3 Frostfall 412": look("3 Frostfall 412 AF, a Moonday"),
    "412-415": look("Some time from 412 to 415 AF", { lasted: ["412", "415"] }),
    "year 961": look("Counts as year 961 day 1, as before", { anew: "Count the whole year" }),
    "year 5 day 3": look("Year 5 day 3"),
  };
  invoke.mockReset();
  invoke.mockImplementation((_: string, { text }: { text: string }) => Promise.resolve(answers[text] ?? look(`? ${text}`, { read: false })));
});
afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

const of = { timeline: "canon", id: "a", relationship: false, loads: 0 };
function Two({ start = "", other = "" }: { start?: string; other?: string }) {
  const [value, setValue] = useState(start);
  return (
    <>
      <DateBox
        of={of}
        end="from"
        value={value}
        input={{ "aria-label": "From" }}
        onChange={(t) => (changes.push(t), setValue(t))}
        onAnew={() => changes.push("anew")}
        onBoth={other ? undefined : (...both) => (changes.push(both), setValue(both[0]))}
      />
      <button type="button">After</button>
    </>
  );
}
const box = () => screen.getByLabelText<HTMLInputElement>("From");
const type = (value: string) => fireEvent.change(box(), { target: { value } });
const wait = (ms: number) => act(() => vi.advanceTimersByTimeAsync(ms));
const shown = () => document.querySelector(".date-help p")?.textContent ?? "";
const aloud = () => document.querySelector("[aria-live]")!.textContent;
const told = () => document.getElementById(box().getAttribute("aria-describedby") ?? "none")?.textContent ?? "";

test("the line follows after a pause and a screen reader hears it later, once", async () => {
  render(<Two />);
  act(() => box().focus());
  for (const t of ["4", "41", "412"]) (type(t), await wait(100));
  expect(invoke).not.toHaveBeenCalled();
  await wait(200);
  expect(invoke.mock.calls).toEqual([["look_at_date", { text: "412", place: { timeline: "canon", id: "a", relationship: false, field: null, end: "from" } }]]);
  expect(shown()).toBe("Some time in 412 AF");
  expect(told()).toBe("Some time in 412 AF");
  expect(aloud()).toBe("");
  await wait(1000);
  expect(aloud()).toBe("Some time in 412 AF");
  expect(changes).toEqual(["4", "41", "412"]);
});

test("a late answer never replaces a newer one", async () => {
  let late!: (l: DateLook) => void;
  answers["41"] = new Promise((r) => (late = r));
  render(<Two />);
  act(() => box().focus());
  type("41");
  await wait(300);
  type("412");
  await wait(300);
  await act(async () => late(look("Some time in 41 AF")));
  expect(shown()).toBe("Some time in 412 AF");
});

test("no answer says nothing and stops nothing", async () => {
  invoke.mockRejectedValue("gone");
  render(<Two />);
  act(() => box().focus());
  type("412");
  await wait(2000);
  expect(shown()).toBe("");
  expect(box().getAttribute("aria-invalid")).toBeNull();
  expect(changes).toEqual(["412"]);
});

test("what isn't understood is said, kept, and its offers are buttons right behind the box", async () => {
  render(<Two />);
  act(() => box().focus());
  type("3 Frostfal 412");
  await wait(300);
  expect(shown()).toContain("Your words are kept.");
  expect(box().getAttribute("aria-invalid")).toBe("true");
  expect(box().value).toBe("3 Frostfal 412");
  const offer = screen.getByRole("button", { name: "3 Frostfall 412" });
  expect(box().compareDocumentPosition(offer) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  await wait(1000);
  expect(aloud()).toContain("One suggestion");
  vi.useRealTimers();
  expect((await axe.run(document.body, { rules: { "color-contrast": { enabled: false }, region: { enabled: false } } })).violations).toEqual([]);
  vi.useFakeTimers();
  // With Tab to the offer: the box is still being used.
  act(() => offer.focus());
  fireEvent.click(offer);
  expect(changes.at(-1)).toBe("3 Frostfall 412");
  expect(document.activeElement).toBe(box());
  await wait(300);
  expect(shown()).toBe("3 Frostfall 412 AF, a Moonday");
  expect(box().getAttribute("aria-invalid")).toBeNull();
});

test("left, it takes one line and says only what the words don't", async () => {
  render(<Two start="3 Frostfal 412" />);
  await wait(0);
  expect(shown()).toBe("Not understood");
  expect(told()).toContain("Frostfal");
  expect(screen.queryByRole("group")).toBeNull();
  act(() => box().focus());
  await wait(0);
  expect(screen.getByRole("group")).toBeTruthy();
  type("year 5 day 3");
  await wait(300);
  expect(shown()).toBe("Year 5 day 3");
  act(() => screen.getByText("After").focus());
  await wait(0);
  expect(shown()).toBe("");
});

test("a range can fill both ends, unless the other one has a date", async () => {
  const { unmount } = render(<Two start="412-415" />);
  act(() => box().focus());
  await wait(0);
  fireEvent.click(screen.getByRole("button", { name: "It lasted from 412 to 415" }));
  expect(changes).toEqual([["412", "415"]]);
  expect(box().value).toBe("412");
  unmount();
  render(<Two start="412-415" other="year 9" />);
  act(() => box().focus());
  await wait(0);
  expect(shown()).toContain("Some time");
  expect(screen.queryByRole("button", { name: /lasted/ })).toBeNull();
});

test("a date from before says how it counts and is read anew without other words", async () => {
  render(<Two start="year 961" />);
  await wait(0);
  expect(shown()).toBe("Counts as year 961 day 1, as before");
  act(() => box().focus());
  await wait(0);
  fireEvent.click(screen.getByRole("button", { name: "Count the whole year" }));
  expect(changes).toEqual(["anew"]);
  expect(box().value).toBe("year 961");
  expect(document.activeElement).toBe(box());
});

test("the panel comes into view when it appears and when it gets offers, not at every key", async () => {
  const seen = vi.fn();
  Element.prototype.scrollIntoView = function (at) {
    seen((this as Element).className, at);
  };
  render(<Two />);
  act(() => box().focus());
  type("412");
  await wait(300);
  expect(seen.mock.calls).toEqual([["date-help", { block: "nearest" }]]);
  type("year 5 day 3");
  await wait(300);
  expect(seen).toHaveBeenCalledTimes(1);
  type("3 Frostfal 412");
  await wait(300);
  expect(seen).toHaveBeenCalledTimes(2);
});

test("Escape puts the line away first, and only then what is around it", async () => {
  const around = vi.fn();
  render(<div onKeyDown={around}><Two /></div>);
  act(() => box().focus());
  type("3 Frostfal 412");
  await wait(300);
  act(() => screen.getByRole("button", { name: "3 Frostfall 412" }).focus());
  fireEvent.keyDown(document.activeElement!, { key: "Escape" });
  expect(around).not.toHaveBeenCalled();
  expect(shown()).toBe("");
  expect(document.activeElement).toBe(box());
  fireEvent.keyDown(box(), { key: "Escape" });
  expect(around).toHaveBeenCalledTimes(1);
  // Typing on brings it back.
  type("412");
  await wait(300);
  expect(shown()).toBe("Some time in 412 AF");
});

test("offers for words that were changed since are gone at once", async () => {
  render(<Two />);
  act(() => box().focus());
  type("3 Frostfal 412");
  await wait(300);
  expect(screen.getByRole("group")).toBeTruthy();
  type("3 Frostfal 41");
  expect(screen.queryByRole("group")).toBeNull();
});

test("a range pressed in the box of the end leaves the end there", async () => {
  const both = vi.fn();
  render(<DateBox of={of} end="to" value="412-415" input={{ "aria-label": "From" }} onChange={() => {}} onAnew={() => {}} onBoth={both} />);
  act(() => box().focus());
  await wait(0);
  fireEvent.click(screen.getByRole("button", { name: "It lasted from 412 to 415" }));
  // Also before the change comes back from outside.
  expect(both).toHaveBeenCalledWith("412", "415");
  expect(box().value).toBe("415");
});

test("left, words that could be read by now say that they don't count yet", async () => {
  answers["circa 412"] = look("Doesn't count yet: it couldn't be read before", { read: false, anew: "Count it: about year 412" });
  render(<Two start="circa 412" />);
  await wait(0);
  expect(shown()).toBe("Doesn't count yet");
});
