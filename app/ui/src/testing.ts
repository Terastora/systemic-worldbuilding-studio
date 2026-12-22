// Test helpers for the text editor. jsdom has no layout, so positions are stubbed.
import { act, screen } from "@testing-library/react";
import type { Editor } from "@tiptap/react";

const rect = () => ({ left: 0, right: 0, top: 0, bottom: 0, width: 0, height: 0, x: 0, y: 0, toJSON: () => ({}) });
Range.prototype.getBoundingClientRect = rect;
Range.prototype.getClientRects = () => Object.assign([rect()], { item: () => rect() }) as unknown as DOMRectList;

/** The visual editor on the page. */
export const bodyEditor = () => (screen.getByLabelText("Body") as unknown as { editor: Editor }).editor;
/** Replaces the whole text. */
export const typeBody = (text: string) => act(() => void bodyEditor().chain().selectAll().insertContent({ type: "text", text }).run());
/** Types at the cursor, one character at a time, through the same handlers the keyboard uses. */
export function type(text: string) {
  const { view } = bodyEditor();
  for (const c of text)
    act(() => {
      const { from, to } = view.state.selection;
      if (!view.someProp("handleTextInput", (f) => f(view, from, to, c, () => view.state.tr.insertText(c, from, to)))) view.dispatch(view.state.tr.insertText(c, from, to));
    });
}
export const press = (key: string, extra: KeyboardEventInit = {}) =>
  act(() => void bodyEditor().view.dom.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true, ...extra })));
/** The strip of open pages in a universe. */
export const openPages = () => screen.getByRole("navigation", { name: "Open pages" });
