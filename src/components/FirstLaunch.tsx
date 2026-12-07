import { FolderOpenIcon } from "@phosphor-icons/react";
import { useTranslation } from "react-i18next";

interface Props {
  onAddFolder: () => void;
}

export function FirstLaunch({ onAddFolder }: Props) {
  const { t } = useTranslation("library");

  return (
    <main className="first-launch">
      <div className="first-launch-card">
        <FolderOpenIcon className="first-launch-icon" size={24} aria-hidden />
        <h1>{t("firstLaunch.title")}</h1>
        <p>{t("firstLaunch.body")}</p>
        <button type="button" className="btn btn-primary" onClick={onAddFolder}>{t("firstLaunch.chooseFolder")}</button>
      </div>
    </main>
  );
}
