import { DownloadSimpleIcon } from "@phosphor-icons/react";
import { useTranslation } from "react-i18next";
import type { AppUpdate } from "../../lib/useAppUpdate";
import type { AvailableUpdate } from "../../lib/updates";
import { Dialog } from "../../ui/Dialog";

export function UpdateReleaseNotes({ release }: { release: AvailableUpdate }) {
  const { t } = useTranslation("settings");
  if (!release.notes) return null;
  return (
    <section className="settings-release-notes">
      <h3>{t("about.updates.notes")}</h3>
      <p>{release.notes}</p>
    </section>
  );
}

export function UpdateActions({ updater }: { updater: AppUpdate }) {
  const { t } = useTranslation("settings");
  const { state } = updater;
  const hasRelease = "release" in state;
  const message =
    state.kind === "checking" ? t("about.updates.checking")
      : state.kind === "upToDate" ? t("about.updates.upToDate")
        : state.kind === "skipped" ? t("about.updates.skippedDev")
          : state.kind === "installing" ? t("about.updates.downloading")
            : state.kind === "available" ? t("about.updates.availableStatus", { version: state.release.version })
              : "message" in state ? state.message : null;
  const busy = state.kind === "checking" || state.kind === "installing";
  const label = hasRelease
    ? t(state.kind === "installError" ? "about.updates.retry" : state.kind === "installing" ? "about.updates.dialog.installing" : "about.updates.dialog.install")
    : t("about.updates.check");

  return (
    <>
      <div className="settings-row">
        {message ? <span className="settings-row-text" role={"message" in state ? "alert" : "status"}>{message}</span> : null}
        <button type="button" disabled={busy} className={`btn ${hasRelease ? "btn-primary" : "btn-secondary"}`}
          onClick={hasRelease ? updater.install : updater.check}>{label}</button>
      </div>
      {state.kind === "installing" ? <progress aria-label={t("about.updates.downloading")} /> : null}
    </>
  );
}

export function UpdateAvailableDialog({ updater }: { updater: AppUpdate }) {
  const { t } = useTranslation("settings");
  if (!("release" in updater.state)) return null;
  const { release } = updater.state;
  const installing = updater.state.kind === "installing";
  return (
    <Dialog width={452} label={t("about.updates.dialog.title")} onClose={updater.dismiss}
      onBeforeClose={() => !installing}>
      <div className="dialog-head">
        <DownloadSimpleIcon size={19} />
        <div>
          <h2 className="dialog-title">{t("about.updates.dialog.title")}</h2>
          <p className="dialog-body">{t("about.updates.dialog.body", { version: release.version })}</p>
        </div>
      </div>
      <UpdateReleaseNotes release={release} />
      <div className="settings-update-actions">
        <button type="button" className="btn btn-secondary" disabled={installing} onClick={updater.dismiss}>
          {t("about.updates.later")}
        </button>
        <UpdateActions updater={updater} />
      </div>
    </Dialog>
  );
}
