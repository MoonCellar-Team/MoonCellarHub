import { LOCALE_OPTIONS, useI18n, type Locale } from "../lib/i18n";
import { Box, Button, SectionTitle, Select, StatusBadge, ToggleSwitch } from "../mooncellar-ui";
import type { TrayStatus } from "../types";

export function SettingsPage({
  locale,
  dataDir,
  gpu,
  tray,
  isTauri,
  onChangeLocale,
  onSetCloseToTray,
  onQuit,
  onCopy,
  onBack,
}: {
  locale: Locale;
  dataDir: string;
  gpu: string;
  tray: TrayStatus;
  isTauri: boolean;
  onChangeLocale: (next: Locale) => void;
  onSetCloseToTray: (closeToTray: boolean) => void;
  onQuit: () => void;
  onCopy: (text: string) => void;
  onBack: () => void;
}) {
  const { t } = useI18n();
  const exitOnClose = !tray.closeToTray;

  return (
    <>
      <Box>
        <div className="mc-row mc-row--between">
          <SectionTitle>{t("settings.title")}</SectionTitle>
          <Button kind="ghost" onClick={onBack}>
            {t("common.back")}
          </Button>
        </div>

        <div className="mch-field-col">
          <span className="mch-list-row__title">{t("settings.languageTitle")}</span>
          <Select
            value={locale}
            options={LOCALE_OPTIONS.map((opt) => ({
              value: opt.value,
              label: opt.label,
              sub: opt.sub,
            }))}
            placeholder={t("common.selectPlaceholder")}
            searchPlaceholder={t("common.search")}
            resetLabel={t("common.reset")}
            emptyLabel={t("common.nothingFound")}
            onChange={(value) => onChangeLocale(value as Locale)}
          />
          <p className="mc-caption">{t("settings.languageCaption")}</p>
        </div>

        <div className="mc-row mc-row--between">
          <span className="mch-list-row__title">{t("settings.trayTitle")}</span>
          <StatusBadge tone={tray.available ? "positive" : "attention"}>
            {tray.available ? t("settings.trayAvailable") : t("settings.trayUnavailable")}
          </StatusBadge>
        </div>

        <ToggleSwitch
          label={t("settings.exitOnCloseLabel")}
          checked={exitOnClose}
          onChange={(nextExitOnClose) => onSetCloseToTray(!nextExitOnClose)}
        />

        <p className="mc-caption">
          {!tray.available
            ? t("settings.trayUnavailableHint")
            : exitOnClose
              ? t("settings.exitOnCloseHint")
              : t("settings.minimizeToTrayHint")}
        </p>

        {isTauri && (
          <div className="mc-row">
            <Button kind="danger" onClick={onQuit}>
              {t("settings.quitApp")}
            </Button>
          </div>
        )}
      </Box>

      <Box>
        <SectionTitle>{t("settings.dataAndSystem")}</SectionTitle>
        <div className="mch-list">
          <div className="mch-list-row">
            <div className="mch-list-row__main">
              <span className="mch-list-row__title">{t("settings.dataDir")}</span>
              <span className="mch-list-row__sub">{dataDir}</span>
            </div>
            <Button kind="ghost" onClick={() => onCopy(dataDir)}>
              {t("settings.copyPath")}
            </Button>
          </div>
          <div className="mch-list-row">
            <div className="mch-list-row__main">
              <span className="mch-list-row__title">{t("settings.gpu")}</span>
              <span className="mch-list-row__sub">{gpu}</span>
            </div>
          </div>
        </div>
      </Box>
    </>
  );
}
