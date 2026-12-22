import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { PageMenu, usePicture } from "./pictures";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...a: unknown[]) => invoke(...a) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));

let stored: Record<string, string>;
const onError = vi.fn();
beforeEach(() => {
  stored = {};
  onError.mockReset();
  invoke.mockReset();
  invoke.mockImplementation((cmd: string, args: { owner: string } | Uint8Array) => {
    if (cmd === "set_picture") stored[JSON.parse(new TextDecoder().decode(args as Uint8Array).split("\n")[0])[0]] = "abc";
    if (cmd === "clear_picture") delete stored[(args as { owner: string }).owner];
    return Promise.resolve(cmd === "list_pictures" ? { ...stored } : undefined);
  });
});
afterEach(cleanup);

const opened = vi.fn();
const items = (at: { owner: string }, isCard: boolean) => [[{ label: isCard ? "Open" : "New type", icon: null, run: () => opened(at.owner) }]];
const Shown = () => <output>{usePicture("type:place") ?? "map"}</output>;
const page = () => {
  render(
    <main>
      <PageMenu page={{ owner: "universe", name: "Vael" }} items={items} onError={onError} />
      <button type="button" data-picture="type:place" data-name="Places">
        <span>2 places</span>
      </button>
      <p>Background</p>
      <input aria-label="Name" />
      <Shown />
    </main>,
  );
  return act(async () => {});
};
const pick = (file: File) => act(async () => void fireEvent.change(screen.getByLabelText("Picture file"), { target: { files: [file] } }));
const png = () => new File([new Uint8Array([1, 2, 10, 3])], "salt marsh.png", { type: "image/png" });

test("right_clicking_a_card_offers_a_picture_for_that_card", async () => {
  await page();
  expect(fireEvent.contextMenu(screen.getByText("2 places"), { clientX: 40, clientY: 50 })).toBe(false);
  expect(screen.getByRole("menu", { name: "Places" })).toBeTruthy();
  fireEvent.click(screen.getByRole("menuitem", { name: "Choose a picture…" }));
  await pick(png());
  const sent = invoke.mock.calls.find(([cmd]) => cmd === "set_picture")![1] as Uint8Array;
  const line = JSON.stringify(["type:place", "salt marsh.png"]) + "\n";
  expect(new TextDecoder().decode(sent.slice(0, line.length))).toBe(line);
  expect([...sent.slice(line.length)]).toEqual([1, 2, 10, 3]);
  await waitFor(() => expect(screen.getByRole("status", { hidden: true }).textContent).toBe("abc"));
});

test("a_right_click_lists_the_actions_and_the_picture_is_one_of_them", async () => {
  await page();
  fireEvent.contextMenu(screen.getByText("2 places"));
  const names = () => screen.getAllByRole("menuitem").map((i) => i.textContent!.trim());
  expect(names()).toEqual(["Open", "Choose a picture…"]);
  expect(document.activeElement?.textContent).toContain("Open");
  fireEvent.keyDown(document.activeElement!, { key: "ArrowUp" });
  expect(document.activeElement?.textContent).toContain("Choose a picture…");
  fireEvent.keyDown(document.activeElement!, { key: "ArrowDown" });
  fireEvent.click(document.activeElement!);
  expect(opened).toHaveBeenCalledWith("type:place");
  expect(screen.queryByRole("menu")).toBeNull();
  fireEvent.contextMenu(screen.getByText("Background"));
  expect(names()).toEqual(["New type", "Choose a picture…"]);
  fireEvent.click(screen.getByRole("button", { name: "Page picture" }));
  expect(names()).toEqual(["Choose a picture…"]);
});

test("a_chosen_picture_can_be_taken_away_again", async () => {
  stored = { "type:place": "abc" };
  await page();
  fireEvent.contextMenu(screen.getByText("2 places"));
  expect(screen.getByRole("menuitem", { name: "Change picture…" })).toBeTruthy();
  await act(async () => void fireEvent.click(screen.getByRole("menuitem", { name: "Go back to the drawn map" })));
  expect(invoke).toHaveBeenCalledWith("clear_picture", { owner: "type:place" });
  await waitFor(() => expect(screen.getByRole("status", { hidden: true }).textContent).toBe("map"));
});

test("right_clicking_the_background_or_the_button_is_for_the_page_itself", async () => {
  await page();
  fireEvent.contextMenu(screen.getByText("Background"));
  expect(screen.getByRole("menu", { name: "Vael" })).toBeTruthy();
  fireEvent.keyDown(screen.getByRole("menuitem", { name: "New type" }), { key: "Escape" });
  expect(screen.queryByRole("menu")).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Page picture" }));
  expect(screen.getByRole("menu", { name: "Vael" })).toBeTruthy();
});

test("a_second_picture_waits_until_the_first_is_saved", async () => {
  await page();
  let finish = () => {};
  invoke.mockImplementation((cmd: string) => (cmd === "set_picture" ? new Promise<void>((done) => (finish = done)) : Promise.resolve({})));
  fireEvent.click(screen.getByRole("button", { name: "Page picture" }));
  fireEvent.click(screen.getByRole("menuitem"));
  await pick(png());
  fireEvent.contextMenu(screen.getByText("Background"));
  const choose = () => screen.getByRole("menuitem", { name: "Choose a picture…" });
  expect(choose().getAttribute("aria-disabled")).toBe("true");
  await act(async () => finish());
  expect(choose().getAttribute("aria-disabled")).toBe("false");
});

test("text_boxes_keep_their_own_menu", async () => {
  await page();
  expect(fireEvent.contextMenu(screen.getByLabelText("Name"))).toBe(true);
  expect(screen.queryByRole("menu")).toBeNull();
});

test("a_refused_picture_is_explained", async () => {
  await page();
  fireEvent.click(screen.getByRole("button", { name: "Page picture" }));
  fireEvent.click(screen.getByRole("menuitem"));
  invoke.mockImplementation((cmd: string) => (cmd === "set_picture" ? Promise.reject({ kind: "Refused", message: "not a picture" }) : Promise.resolve({})));
  await pick(png());
  expect(onError).toHaveBeenLastCalledWith("not a picture");
  const huge = png();
  Object.defineProperty(huge, "size", { value: 50 * 1024 * 1024 });
  await pick(huge);
  expect(onError).toHaveBeenLastCalledWith("The picture is larger than 40 MB");
});
