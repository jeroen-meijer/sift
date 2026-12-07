import type { ComponentProps } from "react";

type Props = ComponentProps<"button"> & {
  layout?: "icon" | "label" | "row";
  selected?: boolean;
};

export function ChromeButton({ layout = "icon", selected, className, ref, type = "button", ...props }: Props) {
  return (
    <button
      {...props}
      ref={ref}
      type={type}
      data-selected={selected ? true : undefined}
      className={`chrome-button chrome-button--${layout}${className ? ` ${className}` : ""}`}
    />
  );
}
