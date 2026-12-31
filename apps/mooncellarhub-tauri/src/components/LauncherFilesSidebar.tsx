import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { formatBytes } from "../lib/downloads";
import { useI18n } from "../lib/i18n";
import { invokeOrFallback } from "../lib/tauri";
import { Button, Input, LoadingState, Segmented } from "../mooncellar-ui";
import type { GameFileEntry } from "../types";
import { PathPicker } from "./PathPicker";

export function LauncherFilesSidebar({
  dir,
  selectedPath,
  autoSelectFirst = false,
  onChangeDir,
  onSelectFile,
  onNotify,
}: {
  dir: string;
  selectedPath: string;
  autoSelectFirst?: boolean;
  onChangeDir: (nextDir: string) => void;
  onSelectFile: (filePath: string) => void;
  onNotify: (title: string, text: string) => void;
}) {
  const { t } = useI18n();
  const [files, setFiles] = useState<GameFileEntry[]>([]);
  const [loading, setLoading] = useState(false);
  const [filter, setFilter] = useState("");
  const [filterTab, setFilterTab] = useState(0); // 0 = launchable, 1 = all
  const autoSelectedDirRef = useRef<string | null>(null);
  const onSelectFileRef = useRef(onSelectFile);
  onSelectFileRef.current = onSelectFile;
  const onNotifyRef = useRef(onNotify);
  onNotifyRef.current = onNotify;
  const tRef = useRef(t);
  tRef.current = t;
  const requestIdRef = useRef(0);

  const trimmedDir = dir.trim();

  const loadFiles = useCallback(
    async (targetDir: string, shouldAutoSelect: boolean) => {
      const reqId = ++requestIdRef.current;
      if (!targetDir) {
        setFiles([]);
        setLoading(false);
        return;
      }
      setLoading(true);
      try {
        const list = await invokeOrFallback<GameFileEntry[]>(
          "mooncellar_list_game_files",
          { dir: targetDir },
          () => [],
        );
        if (reqId !== requestIdRef.current) return;
        setFiles(list);
        if (shouldAutoSelect && autoSelectedDirRef.current !== targetDir) {
          autoSelectedDirRef.current = targetDir;
          const isCrackPath = (rel: string) =>
            /(^|\/)(crack|cracks|nocd|no-cd|no_cd|nodvd|no-dvd|no_dvd|tabletka|таблетка|кряк)(\/|$)/i.test(
              rel,
            );
          const first =
            list.find((f) => f.launchable && !isCrackPath(f.relativePath)) ??
            list.find((f) => f.launchable && !list.some((x) => /\.(mdf|iso|nrg)$/i.test(x.name))) ??
            null;
          if (first) {
            onSelectFileRef.current(first.path);
          }
        }
      } catch (err) {
        if (reqId === requestIdRef.current) {
          onNotifyRef.current(tRef.current("common.error"), String(err));
        }
      } finally {
        if (reqId === requestIdRef.current) {
          setLoading(false);
        }
      }
    },
    [],
  );

  useEffect(() => {
    if (!trimmedDir) {
      requestIdRef.current += 1;
      setFiles([]);
      setLoading(false);
      autoSelectedDirRef.current = null;
      return;
    }
    setFilter("");
    setFilterTab(0);
    const shouldAutoSelect = Boolean(autoSelectFirst && !selectedPath.trim());
    void loadFiles(trimmedDir, shouldAutoSelect);
    return () => {
      requestIdRef.current += 1;
    };
    // Intentionally omit selectedPath so changing the selected file does not re-scan the folder.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [trimmedDir, autoSelectFirst, loadFiles]);

  const launchableCount = useMemo(() => files.filter((f) => f.launchable).length, [files]);

  const filteredFiles = useMemo(() => {
    const q = filter.trim().toLowerCase();
    const base =
      filterTab === 0 && launchableCount > 0 ? files.filter((f) => f.launchable) : files;
    if (!q) return base;
    return base.filter(
      (f) =>
        f.name.toLowerCase().includes(q) ||
        f.relativePath.toLowerCase().includes(q) ||
        f.ext.toLowerCase().includes(q),
    );
  }, [files, filter, filterTab, launchableCount]);

  return (
    <aside className="mch-editor-files-sidebar">
      <div className="mc-row mc-row--between">
        <span className="mch-field-label">
          {t("mc.gameFilesTitle")}
          {trimmedDir ? ` (${filteredFiles.length})` : ""}
        </span>
        {trimmedDir && (
          <div className="mc-row">
            <Button
              kind="ghost"
              disabled={loading}
              onClick={() => void loadFiles(trimmedDir, false)}
            >
              {t("mc.rescanFiles")}
            </Button>
            <Button
              kind="ghost"
              onClick={() =>
                void invokeOrFallback("open_folder_path", { path: trimmedDir }, () => {})
              }
            >
              {t("downloads.openFolder")}
            </Button>
          </div>
        )}
      </div>

      <PathPicker
        mode="dir"
        compact
        value={dir}
        onChange={onChangeDir}
        placeholder={t("editor.gameFilesDirPlaceholder")}
      />

      {!trimmedDir ? (
        <p className="mc-caption">{t("editor.gameFilesPickHint")}</p>
      ) : (
        <>
          <Segmented
            items={[
              `${t("mc.gameFilesLaunchable")} (${launchableCount})`,
              `${t("mc.gameFilesAll")} (${files.length})`,
            ]}
            current={filterTab}
            onChange={setFilterTab}
            ariaLabel={t("mc.gameFilesTitle")}
          />

          <Input
            value={filter}
            onChange={setFilter}
            placeholder={t("mc.gameFilesFilterPlaceholder")}
          />

          <div className="mch-editor-files-sidebar__list">
            {loading ? (
              <LoadingState label={t("mc.gameFilesLoading")} />
            ) : filteredFiles.length === 0 ? (
              <p className="mc-caption">{t("mc.gameFilesEmpty")}</p>
            ) : (
              filteredFiles.map((file) => {
                const isActive = selectedPath === file.path;
                const parentDir = file.relativePath.includes("/")
                  ? file.relativePath.slice(0, file.relativePath.lastIndexOf("/"))
                  : ".";
                return (
                  <button
                    key={file.path}
                    type="button"
                    className={`mch-editor-files-sidebar__file${
                      isActive ? " mch-editor-files-sidebar__file--active" : ""
                    }`}
                    title={file.relativePath}
                    onClick={() => onSelectFile(file.path)}
                  >
                    <div className="mch-editor-files-sidebar__file-top">
                      <span className="mch-editor-files-sidebar__file-name">{file.name}</span>
                      {file.ext && (
                        <span className="mch-editor-files-sidebar__file-ext">{file.ext}</span>
                      )}
                    </div>
                    <div className="mch-editor-files-sidebar__file-meta">
                      <span className="mch-editor-files-sidebar__file-rel">{parentDir}</span>
                      <span>{formatBytes(file.sizeBytes)}</span>
                    </div>
                  </button>
                );
              })
            )}
          </div>
        </>
      )}
    </aside>
  );
}
