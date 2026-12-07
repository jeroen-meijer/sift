import { useTranslation } from "react-i18next";

const symbols: Record<string, string> = {
  "⌘": "command", "⇧": "shift", "⌥": "option", "⌃": "control",
  "↑": "upArrow", "↓": "downArrow", "←": "leftArrow", "→": "rightArrow", "⌫": "backspace",
};

function tokens(hint: string): string[] {
  return hint.match(/[⌘⇧⌥⌃↑↓←→⌫]|[^⌘⇧⌥⌃↑↓←→⌫+]+/gu)?.map((part) => part.trim()).filter(Boolean) ?? [hint];
}

export function ShortcutHint({ hint, variant = "menu", gesture }: {
  hint: string | readonly string[];
  variant?: "menu" | "caps" | "inline";
  gesture?: "click" | "drag";
}) {
  const { t } = useTranslation("common");
  const groups = (typeof hint === "string" ? [hint] : hint).map(tokens);
  const name = groups
    .map((group) => group.map((key) => symbols[key] ? t(`keys.${symbols[key]}`) : key).join(t("keys.plus")))
    .join(t("keys.alternative"));
  return (
    <span className={`shortcut-hint shortcut-${variant}${variant === "menu" ? " menu-hint" : ""}`}
      role={variant === "menu" ? undefined : "img"}
      aria-label={variant === "menu" ? undefined : name + (gesture ? t("keys.plus") + t(`keys.${gesture}`) : "")}
      aria-hidden={variant === "menu" ? true : undefined}>
      {groups.map((group, index) => (
        <span key={index} className="shortcut-group" aria-hidden>
          {index > 0 ? <span>{t("keys.or")}</span> : null}
          {group.map((key, position) => (
            <span key={position} className="shortcut-part">
              {position > 0 && variant !== "menu" ? <span>+</span> : null}
              <kbd className={symbols[key] ? "shortcut-symbol" : undefined}>{key}</kbd>
            </span>
          ))}
        </span>
      ))}
      {gesture ? <span aria-hidden>+ {t(`keys.${gesture}`)}</span> : null}
    </span>
  );
}
