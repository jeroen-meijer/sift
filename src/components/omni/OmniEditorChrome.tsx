import { XIcon } from "@phosphor-icons/react";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";

export function OmniEditorChrome({ title, children, hint, onConfirm, onCancel }: {
  title: string;
  children: ReactNode;
  hint?: ReactNode;
  onConfirm: () => void;
  onCancel: () => void;
}) {
  const { t } = useTranslation("common");
  return (
    <section className="omni-editor" aria-label={title}>
      <header className="omni-editor-header">
        <h2>{title}</h2>
        <button type="button" className="btn-icon" aria-label={t("action.close")} onClick={onCancel}><XIcon size={16} /></button>
      </header>
      <div className="omni-editor-body">{children}</div>
      {hint ? <div className="omni-editor-hint">{hint}</div> : null}
      <footer className="omni-editor-footer">
        <button type="button" className="btn btn-ghost" onClick={onCancel}>{t("action.cancel")}</button>
        <button type="button" className="btn btn-primary" onClick={onConfirm}>{t("action.apply")}</button>
      </footer>
    </section>
  );
}
