import type { ComponentProps } from "react";

export function PopupSurface({ className, ...props }: ComponentProps<"div">) {
  return <div {...props} className={className ? `popup-surface ${className}` : "popup-surface"} />;
}
