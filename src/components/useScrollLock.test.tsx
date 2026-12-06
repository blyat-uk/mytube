import { describe, it, expect } from "vitest";
import { render } from "@testing-library/react";
import { useScrollLock } from "./useScrollLock";

function Dialog({ active = true }: { active?: boolean }) {
  useScrollLock(active);
  return null;
}

const locked = () => document.documentElement.classList.contains("modal-open");

describe("useScrollLock", () => {
  it("holds the feed while any dialog is open, a stacked one included", () => {
    const add = render(<Dialog />);
    expect(locked()).toBe(true);
    const custom = render(<Dialog />);
    custom.unmount();
    expect(locked()).toBe(true);
    add.unmount();
    expect(locked()).toBe(false);
  });

  it("follows a dialog that stays mounted while closed", () => {
    const add = render(<Dialog active={false} />);
    expect(locked()).toBe(false);
    add.rerender(<Dialog active />);
    expect(locked()).toBe(true);
    add.rerender(<Dialog active={false} />);
    expect(locked()).toBe(false);
    add.unmount();
  });
});
