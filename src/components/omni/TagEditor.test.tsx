import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import "../../i18n";
import { TagEditor } from "./TagEditor";

describe("TagEditor", () => {
  it("applies with Tab after a tag has already been selected", () => {
    const onConfirm = vi.fn();
    render(
      <TagEditor value={{ include: ["Drums"], exclude: [] }} tags={[]} tagCounts={new Map()}
        onChange={vi.fn()} onCancel={vi.fn()} onConfirm={onConfirm} />,
    );
    expect(fireEvent.keyDown(screen.getByRole("textbox"), { key: "Tab" })).toBe(false);
    expect(onConfirm).toHaveBeenCalledOnce();
  });

  it("includes the highlighted tag in the draft submitted with Tab", () => {
    const onConfirm = vi.fn();
    render(
      <TagEditor value={{ include: [], exclude: [] }} tagCounts={new Map()}
        tags={[{ id: 1, name: "Drums", path: "Drums", parent_id: null, color: null, sample_count: 2, children: [] }]}
        onChange={vi.fn()} onCancel={vi.fn()} onConfirm={onConfirm} />,
    );
    const input = screen.getByRole("textbox");
    fireEvent.change(input, { target: { value: "dr" } });
    fireEvent.keyDown(input, { key: "Tab" });
    expect(onConfirm).toHaveBeenCalledWith({ include: ["Drums"], exclude: [] });
  });
});
