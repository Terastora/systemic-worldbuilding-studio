import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import { beforeClose } from "./api";
import Export from "./Export";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...a: unknown[]) => invoke(...a) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));
afterEach(cleanup);
const press = () => act(async () => void fireEvent.click(screen.getByRole("button", { name: "Export" })));

test("exports_where_asked_and_leaves_the_history_out_unless_it_is_ticked", async () => {
  invoke.mockResolvedValue({ path: "E:/Out/Vael", entries: 1, pictures: 2, missing: 0 });
  render(<Export path="F:/W/Vael" />);
  await press();
  expect(invoke).toHaveBeenLastCalledWith("export_universe", { path: "F:/W/Vael", folder: null, history: false });
  expect(screen.getByRole("status").textContent).toBe("Exported 1 entry and 2 pictures to E:/Out/Vael");
  fireEvent.change(screen.getByLabelText(/^Export folder/), { target: { value: "E:/Out" } });
  fireEvent.click(screen.getByRole("checkbox"));
  await press();
  expect(invoke).toHaveBeenLastCalledWith("export_universe", { path: "F:/W/Vael", folder: "E:/Out", history: true });
});

test("missing_pictures_and_failures_are_told", async () => {
  invoke.mockResolvedValue({ path: "E:/Out/Vael", entries: 3, pictures: 0, missing: 1 });
  render(<Export path="F:/W/Vael" />);
  await press();
  expect(screen.getByRole("alert").textContent).toContain("1 picture file was missing");
  invoke.mockRejectedValue({ kind: "Io", message: "the drive is full" });
  await press();
  expect(screen.getByRole("alert").textContent).toBe("the drive is full");
});

test("what_still_has_to_be_saved_is_saved_first", async () => {
  const order: string[] = [];
  invoke.mockImplementation(async (c: string) => (order.push(c), { path: "E:/Out/Vael", entries: 1, pictures: 0, missing: 0 }));
  beforeClose.save = async () => (await new Promise((r) => setTimeout(r, 5)), void order.push("saved"));
  render(<Export path="F:/W/Vael" />);
  await press();
  await screen.findByText(/^Exported/);
  beforeClose.save = async () => {};
  expect(order).toEqual(["saved", "export_universe"]);
});
