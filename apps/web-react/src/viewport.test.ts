import { describe, expect, it } from "vitest";
import { isMobileWidth, MOBILE_BREAKPOINT, sheetHeight } from "./viewport";

describe("viewport helpers", () => {
  it("derives the mobile sheet height from the measured viewport", () => {
    expect(sheetHeight(true, true, 800)).toBe(496);
    expect(sheetHeight(true, false, 800)).toBe(150);
    expect(sheetHeight(false, true, 800)).toBe(0);
  });

  it("uses a single breakpoint for mobile layout", () => {
    expect(MOBILE_BREAKPOINT).toBe(768);
    expect(isMobileWidth(767)).toBe(true);
    expect(isMobileWidth(768)).toBe(false);
  });
});
