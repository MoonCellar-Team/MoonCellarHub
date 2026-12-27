import { useState } from "react";
import { CodeBox } from "../components/CodeBox";
import { Box, Button, Scrollbar, SectionTitle, Segmented, StatusBadge } from "../mooncellar-ui";
import type {
  LegendaryInstallResult,
  LegendaryStatus,
  LuxtorpedaStatus,
  PackagesFile,
  ProtonRelease,
  ReleaseAsset,
  UmuStatus,
} from "../types";

const SECTIONS = ["UMU и античит", "Proton", "Инструменты", "Каталог"];

const PROTON_SOURCES: Array<{ id: string; label: string; latestName: string }> = [
  { id: "ge", label: "GE-Proton", latestName: "Proton-GE Latest" },
  { id: "cachyos", label: "Proton-CachyOS", latestName: "Proton-CachyOS Latest" },
  { id: "dw", label: "DW-Proton", latestName: "DW-Proton Latest" },
  { id: "wineland", label: "Proton-Wineland", latestName: "Proton-Wineland Latest" },
];

const DEDICATED_RELEASE_PACKAGES = new Set(["Luxtorpeda", "GE-Proton"]);

export function PackagesPage({
  packages,
  umu,
  luxtorpeda,
  legendary,
  busy,
  onUpdateSettings,
  onInstallGit,
  onInstallLatest,
  onFetchReleases,
  onInstallRelease,
  onUmuInstall,
  onUmuInstallComponents,
  onUmuSetupAll,
  onUmuFetchProtonReleases,
  onUmuInstallProtonLatest,
  onUmuInstallProtonRelease,
  onUmuRemoveProton,
  onLuxtorpedaFetchReleases,
  onLuxtorpedaInstallLatest,
  onLuxtorpedaInstallRelease,
  onLegendaryInstall,
  onCopy,
  onNotify,
}: {
  packages: PackagesFile;
  umu: UmuStatus;
  luxtorpeda: LuxtorpedaStatus;
  legendary: LegendaryStatus;
  busy: boolean;
  onUpdateSettings: () => void;
  onInstallGit: (name: string) => void;
  onInstallLatest: (name: string) => void;
  onFetchReleases: (name: string) => Promise<ReleaseAsset[]>;
  onInstallRelease: (name: string, asset: ReleaseAsset) => void;
  onUmuInstall: (force: boolean) => void;
  onUmuInstallComponents: (force: boolean) => void;
  onUmuSetupAll: (force: boolean) => void;
  onUmuFetchProtonReleases: (source: string) => Promise<ProtonRelease[]>;
  onUmuInstallProtonLatest: (source: string) => void;
  onUmuInstallProtonRelease: (source: string, release: ProtonRelease, asLatest: boolean) => void;
  onUmuRemoveProton: (path: string) => void;
  onLuxtorpedaFetchReleases: () => Promise<ReleaseAsset[]>;
  onLuxtorpedaInstallLatest: () => void;
  onLuxtorpedaInstallRelease: (asset: ReleaseAsset) => void;
  onLegendaryInstall: () => Promise<LegendaryInstallResult | null>;
  onCopy: (text: string) => void;
  onNotify: (title: string, text: string) => void;
}) {
  const [sectionIdx, setSectionIdx] = useState(0);
  const [releases, setReleases] = useState<Record<string, ReleaseAsset[]>>({});
  const [luxReleases, setLuxReleases] = useState<ReleaseAsset[] | null>(null);
  const [loadingLux, setLoadingLux] = useState(false);
  const [protonSourceIdx, setProtonSourceIdx] = useState(0);
  const [protonReleases, setProtonReleases] = useState<Record<string, ProtonRelease[]>>({});
  const [loadingProton, setLoadingProton] = useState(false);
  const [lastLegendaryInstall, setLastLegendaryInstall] = useState<LegendaryInstallResult | null>(
    null,
  );

  const activeProtonSource = PROTON_SOURCES[protonSourceIdx];
  const catalogReleases = Object.entries(packages.release).filter(
    ([name]) => !DEDICATED_RELEASE_PACKAGES.has(name),
  );
  const gitPackages = Object.entries(packages.git);

  const loadRel = async (name: string) => {
    try {
      const list = await onFetchReleases(name);
      setReleases((prev) => ({ ...prev, [name]: list }));
    } catch (err) {
      onNotify("Релизы", String(err));
    }
  };

  const loadLuxReleases = async () => {
    setLoadingLux(true);
    try {
      const list = await onLuxtorpedaFetchReleases();
      setLuxReleases(list);
    } catch (err) {
      onNotify("Luxtorpeda", String(err));
    } finally {
      setLoadingLux(false);
    }
  };

  const loadProtonReleases = async (sourceId: string) => {
    setLoadingProton(true);
    try {
      const list = await onUmuFetchProtonReleases(sourceId);
      setProtonReleases((prev) => ({ ...prev, [sourceId]: list }));
    } catch (err) {
      onNotify("Релизы Proton", String(err));
    } finally {
      setLoadingProton(false);
    }
  };

  const handleLegendaryInstall = async () => {
    const res = await onLegendaryInstall();
    if (res) {
      setLastLegendaryInstall(res);
    }
  };

  const legendaryPathHint =
    (lastLegendaryInstall && !lastLegendaryInstall.inPath
      ? lastLegendaryInstall.pathHint
      : null) || (legendary.installed && !legendary.inPath ? legendary.pathHint : null);

  const legendaryBinaryDir = legendary.binaryPath
    ? legendary.binaryPath.replace(/\/[^/]+$/, "")
    : legendary.installDir;

  const legendaryWarnDir =
    (lastLegendaryInstall && !lastLegendaryInstall.inPath
      ? lastLegendaryInstall.installDir
      : null) || (legendary.installed && !legendary.inPath ? legendaryBinaryDir : null);

  return (
    <Box>
      <div className="mc-row mc-row--between">
        <SectionTitle>Пакеты и установка компонентов</SectionTitle>
        <Segmented items={SECTIONS} current={sectionIdx} onChange={setSectionIdx} />
      </div>

      {sectionIdx === 0 && (
        <>
          <SectionTitle>UMU Runtime и античит-компоненты</SectionTitle>
          <div className="mch-list">
            <div className="mch-list-row">
              <div className="mch-list-row__main">
                <div className="mc-row">
                  <span className="mch-list-row__title">umu-run</span>
                  <StatusBadge tone={umu.installed ? "positive" : "attention"}>
                    {umu.installed ? umu.umuVersion || "установлен" : "не установлен"}
                  </StatusBadge>
                  {umu.managed && <StatusBadge tone="accent">встроенный</StatusBadge>}
                </div>
                <span className="mch-list-row__sub">
                  {umu.umuPath || "Скачается автоматически при установке"}
                </span>
              </div>
              <div className="mc-row">
                <Button kind="accent" onClick={() => onUmuInstall(false)} disabled={busy}>
                  {umu.managed ? "Обновить umu-run" : "Установить umu-run"}
                </Button>
                <Button kind="ghost" onClick={() => onUmuSetupAll(false)} disabled={busy}>
                  Установить всё
                </Button>
              </div>
            </div>

            <div className="mch-list-row">
              <div className="mch-list-row__main">
                <div className="mc-row">
                  <span className="mch-list-row__title">EAC и BattlEye runtime</span>
                  <StatusBadge tone={umu.eacInstalled ? "positive" : "attention"}>
                    EAC: {umu.eacInstalled ? "OK" : "нет"}
                  </StatusBadge>
                  <StatusBadge tone={umu.beInstalled ? "positive" : "attention"}>
                    BattlEye: {umu.beInstalled ? "OK" : "нет"}
                  </StatusBadge>
                  {umu.componentsVersion && <StatusBadge>{umu.componentsVersion}</StatusBadge>}
                </div>
                <span className="mch-list-row__sub">
                  Подключаются автоматически при запуске игр
                </span>
              </div>
              <Button onClick={() => onUmuInstallComponents(false)} disabled={busy}>
                {umu.eacInstalled && umu.beInstalled ? "Обновить EAC/BE" : "Установить EAC/BE"}
              </Button>
            </div>
          </div>
        </>
      )}

      {sectionIdx === 1 && (
        <>
          <SectionTitle>Менеджер версий Proton ({umu.protonTools.length})</SectionTitle>
          <p className="mc-caption">
            Каталог установки: <code>{umu.compatibilityDir}</code>
          </p>

          <div className="mc-row">
            {PROTON_SOURCES.map((src) => (
              <Button
                key={src.id}
                kind="accent"
                onClick={() => onUmuInstallProtonLatest(src.id)}
                disabled={busy}
              >
                Обновить {src.latestName}
              </Button>
            ))}
          </div>

          <div className="mc-row mc-row--between">
            <Segmented
              items={PROTON_SOURCES.map((s) => s.label)}
              current={protonSourceIdx}
              onChange={setProtonSourceIdx}
            />
            <Button
              onClick={() => loadProtonReleases(activeProtonSource.id)}
              disabled={busy || loadingProton}
            >
              {loadingProton ? "Загрузка..." : `Показать релизы ${activeProtonSource.label}`}
            </Button>
          </div>

          {protonReleases[activeProtonSource.id] && (
            <Scrollbar maxHeight={220} contentClassName="mch-list">
              {protonReleases[activeProtonSource.id].slice(0, 12).map((rel) => (
                <div key={rel.url} className="mch-list-row">
                  <div className="mch-list-row__main">
                    <div className="mc-row">
                      <span className="mch-list-row__title">{rel.tag}</span>
                      {rel.installed && <StatusBadge tone="positive">установлен</StatusBadge>}
                    </div>
                    <span className="mch-list-row__sub">{rel.assetName}</span>
                  </div>
                  <div className="mc-row">
                    <Button
                      onClick={() => onUmuInstallProtonRelease(activeProtonSource.id, rel, false)}
                      disabled={busy}
                    >
                      Установить
                    </Button>
                    <Button
                      kind="ghost"
                      onClick={() => onUmuInstallProtonRelease(activeProtonSource.id, rel, true)}
                      disabled={busy}
                    >
                      Как Latest
                    </Button>
                  </div>
                </div>
              ))}
            </Scrollbar>
          )}

          <SectionTitle>Установленные сборки Proton ({umu.protonTools.length})</SectionTitle>
          {umu.protonTools.length === 0 ? (
            <p className="mc-caption">
              Установленные сборки Proton не найдены. Нажмите «Обновить Proton-GE Latest» или
              «Proton-CachyOS Latest» выше.
            </p>
          ) : (
            <div className="mch-list">
              {umu.protonTools.map((tool) => (
                <div key={tool.path} className="mch-list-row">
                  <div className="mch-list-row__main">
                    <div className="mc-row">
                      <span className="mch-list-row__title">{tool.name}</span>
                      <StatusBadge tone={tool.isLatestChannel ? "accent" : "neutral"}>
                        {tool.source}
                      </StatusBadge>
                    </div>
                    <span className="mch-list-row__sub">{tool.path}</span>
                  </div>
                  {tool.removable && (
                    <Button
                      kind="danger"
                      onClick={() => onUmuRemoveProton(tool.path)}
                      disabled={busy}
                    >
                      Удалить
                    </Button>
                  )}
                </div>
              ))}
            </div>
          )}
        </>
      )}

      {sectionIdx === 2 && (
        <>
          <SectionTitle>Инструменты совместимости и клиенты</SectionTitle>
          <div className="mch-list">
            <div className="mch-list-row">
              <div className="mch-list-row__main">
                <div className="mc-row">
                  <span className="mch-list-row__title">Luxtorpeda</span>
                  <StatusBadge tone={luxtorpeda.installed ? "positive" : "attention"}>
                    {luxtorpeda.installed ? "установлен" : "не установлен"}
                  </StatusBadge>
                </div>
                <span className="mch-list-row__sub">
                  {luxtorpeda.path || `Каталог установки: ${luxtorpeda.compatibilityDir}`}
                </span>
                {luxReleases && (
                  <div className="mc-row" style={{ marginTop: "var(--gap-x2)" }}>
                    {luxReleases.slice(0, 5).map((asset) => (
                      <Button
                        key={asset.url}
                        onClick={() => onLuxtorpedaInstallRelease(asset)}
                        disabled={busy}
                      >
                        {asset.name}
                      </Button>
                    ))}
                  </div>
                )}
              </div>
              <div className="mc-row">
                <Button onClick={loadLuxReleases} disabled={busy || loadingLux}>
                  {loadingLux ? "Загрузка..." : "Релизы"}
                </Button>
                <Button kind="accent" onClick={onLuxtorpedaInstallLatest} disabled={busy}>
                  {luxtorpeda.installed ? "Обновить" : "Установить последний"}
                </Button>
              </div>
            </div>

            <div className="mch-list-row">
              <div className="mch-list-row__main">
                <div className="mc-row">
                  <span className="mch-list-row__title">Legendary (Epic Games)</span>
                  <StatusBadge tone={legendary.installed ? "positive" : "attention"}>
                    {legendary.installed ? legendary.version || "установлен" : "не установлен"}
                  </StatusBadge>
                  {legendary.installed ? (
                    <StatusBadge tone={legendary.inPath ? "positive" : "attention"}>
                      {legendary.inPath ? "в PATH" : "не в PATH"}
                    </StatusBadge>
                  ) : (
                    <StatusBadge tone={legendary.installDirInPath ? "accent" : "attention"}>
                      {legendary.installDirInPath ? "PATH найден" : "каталог по умолчанию"}
                    </StatusBadge>
                  )}
                </div>
                <span className="mch-list-row__sub">
                  {legendary.binaryPath
                    ? legendary.binaryPath
                    : legendary.installDirInPath
                      ? `Будет установлен в общий каталог из PATH: ${legendary.installDir}`
                      : `Общий каталог пользователя в PATH не найден — будет скачан в ${legendary.installDir}`}
                </span>
              </div>
              <Button kind="accent" onClick={handleLegendaryInstall} disabled={busy}>
                {legendary.installed ? "Обновить Legendary" : "Установить Legendary"}
              </Button>
            </div>
          </div>

          {legendaryPathHint && legendaryWarnDir && (
            <div className="mch-field-col">
              <p className="mc-caption">
                Каталог <code>{legendaryWarnDir}</code> не добавлен в переменную окружения{" "}
                <code>PATH</code>. MoonCellarHub сможет запускать Legendary сразу, но для запуска
                из терминала добавьте строку ниже в конфиг оболочки (<code>~/.bashrc</code> или{" "}
                <code>~/.zshrc</code>):
              </p>
              <CodeBox value={legendaryPathHint} onCopy={onCopy} copyLabel="Копировать" />
            </div>
          )}
        </>
      )}

      {sectionIdx === 3 && (
        <>
          <div className="mc-row mc-row--between">
            <SectionTitle>Каталог настроек и пакетов</SectionTitle>
            <Button kind="accent" onClick={onUpdateSettings} disabled={busy}>
              Обновить каталог настроек
            </Button>
          </div>

          <SectionTitle>Релизные пакеты (GitHub)</SectionTitle>
          {catalogReleases.length === 0 ? (
            <p className="mc-caption">
              Список релизных пакетов пуст — нажмите «Обновить каталог настроек» выше.
            </p>
          ) : (
            <div className="mch-list">
              {catalogReleases.map(([name, pkg]) => (
                <div key={name} className="mch-list-row">
                  <div className="mch-list-row__main">
                    <div className="mc-row">
                      <span className="mch-list-row__title">{name}</span>
                      <StatusBadge>{pkg.extension}</StatusBadge>
                    </div>
                    <span className="mch-list-row__sub">
                      {pkg.author}/{pkg.git_name}
                    </span>
                    {releases[name] && (
                      <div className="mc-row" style={{ marginTop: "var(--gap-x2)" }}>
                        {releases[name].slice(0, 5).map((asset) => (
                          <Button
                            key={asset.url}
                            onClick={() => onInstallRelease(name, asset)}
                            disabled={busy}
                          >
                            {asset.name}
                          </Button>
                        ))}
                      </div>
                    )}
                  </div>
                  <div className="mc-row">
                    <Button onClick={() => loadRel(name)} disabled={busy}>
                      Релизы
                    </Button>
                    <Button kind="accent" onClick={() => onInstallLatest(name)} disabled={busy}>
                      Установить последний
                    </Button>
                  </div>
                </div>
              ))}
            </div>
          )}

          <SectionTitle>Git-пакеты</SectionTitle>
          {gitPackages.length === 0 ? (
            <p className="mc-caption">
              Список Git-пакетов пуст — нажмите «Обновить каталог настроек» выше.
            </p>
          ) : (
            <div className="mch-list">
              {gitPackages.map(([name, pkg]) => (
                <div key={name} className="mch-list-row">
                  <div className="mch-list-row__main">
                    <span className="mch-list-row__title">{name}</span>
                    <span className="mch-list-row__sub">{pkg.url}</span>
                  </div>
                  <Button onClick={() => onInstallGit(name)} disabled={busy}>
                    Установить из git
                  </Button>
                </div>
              ))}
            </div>
          )}
        </>
      )}
    </Box>
  );
}
