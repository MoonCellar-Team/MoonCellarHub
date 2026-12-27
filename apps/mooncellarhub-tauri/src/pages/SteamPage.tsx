import { useEffect, useState } from "react";
import { CodeBox } from "../components/CodeBox";
import { useI18n } from "../lib/i18n";
import { invokeOrFallback } from "../lib/tauri";
import {
  Box,
  Button,
  Input,
  SectionTitle,
  Select,
  StatusBadge,
  ToggleSwitch,
} from "../mooncellar-ui";
import {
  buildSettingValue,
  extractSettingInput,
  isSettingAllowedFor,
  isSettingInputBased,
  parseMarkup,
  type LauncherSetting,
  type SettingGroup,
  type SystemInfo,
} from "../types";

export function SteamPage({
  system,
  catalog,
  onCopy,
}: {
  system: SystemInfo;
  catalog: SettingGroup[];
  onCopy: (text: string) => void;
}) {
  const { t } = useI18n();
  const [selected, setSelected] = useState<LauncherSetting[]>([]);
  const [launchLine, setLaunchLine] = useState("%command%");
  const [filter, setFilter] = useState("");
  const [openGroups, setOpenGroups] = useState<Record<string, boolean>>({});
  const [selectedGameId, setSelectedGameId] = useState<string>("");

  useEffect(() => {
    invokeOrFallback<string>("preview_steam_options", { selected }, () => {
      const prefix = selected.map((s) => s.value).filter(Boolean).join(" ");
      return prefix ? `${prefix} %command%` : "%command%";
    }).then(setLaunchLine);
  }, [selected]);

  const getValue = (name: string) => selected.find((s) => s.name === name)?.value ?? "";

  const setValue = (name: string, value: string) => {
    setSelected((prev) => {
      const rest = prev.filter((s) => s.name !== name);
      return value.trim() ? [...rest, { name, value }] : rest;
    });
  };

  const selectedWineGame = system.steamWine.find((g) => g.appid === selectedGameId);

  return (
    <Box>
      <SectionTitle>{t("steam.title")}</SectionTitle>
      <p className="mc-caption">
        {t("steam.captionPrefix")}
        <code>%command%</code>
        {t("steam.captionSuffix")}
      </p>

      <CodeBox value={launchLine} onCopy={onCopy} copyLabel={t("common.copy")} />

      <div className="mc-row">
        <Button kind="ghost" onClick={() => setSelected([])} disabled={selected.length === 0}>
          {t("steam.resetSelection", { count: selected.length })}
        </Button>
      </div>

      <div className="mc-row mc-row--between">
        <SectionTitle>{t("steam.optionsTitle", { count: selected.length })}</SectionTitle>
        <Input value={filter} onChange={setFilter} placeholder={t("steam.searchPlaceholder")} />
      </div>

      {catalog.length === 0 ? (
        <p className="mc-caption">
          {t("steam.emptyCatalog")}
        </p>
      ) : (
        catalog.map((group) => {
          const q = filter.trim().toLowerCase();
          const items = group.settings.filter((def) => {
            if (!isSettingAllowedFor(def, "steam")) return false;
            if (!q) return true;
            return def.name.toLowerCase().includes(q) || def.text.toLowerCase().includes(q);
          });
          if (items.length === 0) return null;
          const isOpen = Boolean(q) || Boolean(openGroups[group.name]);
          const activeCount = items.filter((def) => Boolean(getValue(def.name))).length;
          return (
            <div key={group.name} className="mch-list">
              <button
                type="button"
                data-mc-focusable=""
                aria-expanded={isOpen}
                className={`mch-category-toggle${isOpen ? " mch-category-toggle--open" : ""}`}
                onClick={() =>
                  setOpenGroups((prev) => ({ ...prev, [group.name]: !prev[group.name] }))
                }
              >
                <span>{group.name}</span>
                <span className="mch-category-toggle__meta">
                  <span>{activeCount > 0 ? `${activeCount} / ${items.length}` : items.length}</span>
                  <span className="mch-category-toggle__chevron" aria-hidden="true">▾</span>
                </span>
              </button>
              {isOpen && items.map((def) => {
                const currentVal = getValue(def.name);
                const enabled = Boolean(currentVal);
                const inputBased = isSettingInputBased(def);
                return (
                  <div key={def.name} className="mch-list-row">
                    <div className="mch-list-row__main">
                      <ToggleSwitch
                        label={def.name}
                        checked={enabled}
                        onChange={(next) => {
                          if (!next) {
                            setValue(def.name, "");
                          } else {
                            setValue(def.name, buildSettingValue(def));
                          }
                        }}
                      />
                      {def.text && (
                        <span className="mc-caption">
                          {parseMarkup(def.text).map((span, idx) => (
                            <span
                              key={idx}
                              className={
                                span.tone === "cyan"
                                  ? "mch-cyan"
                                  : span.tone === "green"
                                    ? "mch-green"
                                    : undefined
                              }
                            >
                              {span.text}
                            </span>
                          ))}
                        </span>
                      )}
                    </div>
                    {enabled && inputBased && (
                      <Input
                        value={extractSettingInput(def, currentVal)}
                        placeholder={def.defaultValue || t("common.valuePlaceholder")}
                        onChange={(raw) => setValue(def.name, buildSettingValue(def, raw))}
                      />
                    )}
                  </div>
                );
              })}
            </div>
          );
        })
      )}

      <SectionTitle>
        {t("steam.libraryTitle", {
          wineCount: system.steamWine.length,
          nativeCount: system.steamNative.length,
        })}
      </SectionTitle>
      <div className="mc-row">
        <StatusBadge tone="accent">GPU: {system.gpu || t("steam.gpuUnknown")}</StatusBadge>
        <StatusBadge>{t("steam.protonBuildsCount", { count: system.protonBuilds.length })}</StatusBadge>
      </div>

      {system.steamWine.length > 0 && (
        <div className="mch-field-col">
          <span className="mch-field-label">{t("steam.selectGameLabel")}</span>
          <Select
            value={selectedGameId}
            placeholder={t("steam.selectGamePlaceholder")}
            searchPlaceholder={t("common.search")}
            resetLabel={t("common.reset")}
            emptyLabel={t("common.nothingFound")}
            isWithReset
            onChange={setSelectedGameId}
            options={system.steamWine.map((g) => ({
              value: g.appid,
              label: g.name,
              sub: g.appid,
            }))}
          />
          {selectedWineGame && (
            <CodeBox value={selectedWineGame.prefix} onCopy={onCopy} copyLabel={t("steam.copyPrefix")} />
          )}
        </div>
      )}
    </Box>
  );
}
