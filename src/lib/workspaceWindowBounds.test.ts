import { describe, expect, it } from "vitest";
import { fitWindowBounds } from "./workspaceWindowBounds";

describe("workspace window bounds", () => {
  it("clamps old settings to the selected view's size range", () => {
    expect(fitWindowBounds({ width: 1440, height: 1600 }, true)).toMatchObject({ width: 550, height: 1050 });
    expect(fitWindowBounds({ width: 480, height: 420 }, false)).toMatchObject({ width: 900, height: 620 });
  });

  it("keeps both bounds usable when the screen is smaller than the normal minimum", () => {
    expect(fitWindowBounds({ width: 1440, height: 900 }, false, { width: 800, height: 590 })).toEqual({
      width: 800, height: 590, limits: { minWidth: 800, maxWidth: 800, minHeight: 590, maxHeight: 590 },
    });
  });
});
