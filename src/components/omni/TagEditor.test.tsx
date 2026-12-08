import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import "../../i18n";
import { TagEditor } from "./TagEditor";

describe("TagEditor", () => {
  it("changes the filter on click and keeps it when the editor closes", () => {
    const onChange = vi.fn();
    const onConfirm = vi.fn();
    const onCancel = vi.fn();
    render(
      <TagEditor value={{ include: [], exclude: [] }} tagCounts={new Map()}
        tags={[{ id: 1, name: "Drums", path: "Drums", parent_id: null, color: null, sample_count: 2, children: [] }]}
        onChange={onChange} onCancel={onCancel} onConfirm={onConfirm} />,
    );
    fireEvent.click(screen.getByText("Drums"));
    expect(onChange).toHaveBeenCalledWith({ include: ["Drums"], exclude: [] });
    expect(onConfirm).not.toHaveBeenCalled();
    expect(screen.queryByRole("button", { name: "Apply" })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Close" }));
    expect(onConfirm).toHaveBeenCalledOnce();
    expect(onCancel).not.toHaveBeenCalled();
  });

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
