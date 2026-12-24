import { useEffect, useState } from "react";
import { CodeBox } from "../components/CodeBox";
import { invokeOrFallback } from "../lib/tauri";
import {
  Box,
  Button,
  Input,
  SectionTitle,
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
  busy,
  onCopy,
  onInstallLuxtorpeda,
}: {
  system: SystemInfo;
  catalog: SettingGroup[];
  busy: boolean;
  onCopy: (text: string) => void;
  onInstallLuxtorpeda: () => void;
}) {
  const [selected, setSelected] = useState<LauncherSetting[]>([]);
  const [launchLine, setLaunchLine] = useState("%command%");
  const [filter, setFilter] = useState("");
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
      <SectionTitle>Конструктор параметров запуска Steam</SectionTitle>
      <p className="mc-caption">
        Включайте нужные опции ниже — строка автоматически соберётся с <code>%command%</code>.
        Скопируйте её в Steam: Свойства игры → Общие → Параметры запуска.
      </p>

      <CodeBox value={launchLine} onCopy={onCopy} copyLabel="Копировать" />

      <div className="mc-row">
        <Button kind="ghost" onClick={() => setSelected([])} disabled={selected.length === 0}>
          Сбросить выбор ({selected.length})
        </Button>
        <Button onClick={onInstallLuxtorpeda} disabled={busy}>
          Установить Luxtorpeda
        </Button>
      </div>

      <div className="mc-row mc-row--between">
        <SectionTitle>Опции для Steam ({selected.length} выбрано)</SectionTitle>
        <Input value={filter} onChange={setFilter} placeholder="Поиск опции (gamemode, mangohud, gamescope...)" />
      </div>

      {catalog.length === 0 ? (
        <p className="mc-caption">
          Каталог settings.json пуст — обновите его на вкладке «Пакеты».
        </p>
      ) : (
        catalog.map((group) => {
          const items = group.settings.filter((def) => {
            if (!isSettingAllowedFor(def, "steam")) return false;
            const q = filter.trim().toLowerCase();
            if (!q) return true;
            return def.name.toLowerCase().includes(q) || def.text.toLowerCase().includes(q);
          });
          if (items.length === 0) return null;
          return (
            <div key={group.name} className="mch-list">
              <StatusBadge tone="accent">{group.name}</StatusBadge>
              {items.map((def) => {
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
                        placeholder={def.defaultValue || "значение"}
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
        Обнаруженная библиотека Steam · Wine ({system.steamWine.length}) / Native ({system.steamNative.length})
      </SectionTitle>
      <div className="mc-row">
        <StatusBadge tone="accent">GPU: {system.gpu || "не определён"}</StatusBadge>
        <StatusBadge>Proton сборок: {system.protonBuilds.length}</StatusBadge>
      </div>

      {system.steamWine.length > 0 && (
        <div className="mch-field-col">
          <span className="mch-field-label">Выберите Steam-игру (Proton/Wine), чтобы скопировать путь к её префиксу:</span>
          <select
            className="mch-select"
            data-mc-focusable=""
            value={selectedGameId}
            onChange={(e) => setSelectedGameId(e.target.value)}
          >
            <option value="">— Выберите игру —</option>
            {system.steamWine.map((g) => (
              <option key={g.appid} value={g.appid}>
                {g.name} ({g.appid})
              </option>
            ))}
          </select>
          {selectedWineGame && (
            <CodeBox value={selectedWineGame.prefix} onCopy={onCopy} copyLabel="Копировать префикс" />
          )}
        </div>
      )}
    </Box>
  );
}
