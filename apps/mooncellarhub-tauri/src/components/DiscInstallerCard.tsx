import { useEffect, useState } from "react";
import { formatBytes } from "../lib/downloads";
import { useI18n } from "../lib/i18n";
import { invokeOrFallback } from "../lib/tauri";
import { Box, Button, SectionTitle, Select, StatusBadge } from "../mooncellar-ui";
import type {
  ApplyCrackResult,
  DiscPreparedResponse,
  DiscReleaseInspection,
} from "../types";

function shortenPrefixExe(path: string): string {
  const lower = path.toLowerCase();
  const idx = lower.indexOf("/drive_c/");
  if (idx >= 0) {
    return "C:\\" + path.slice(idx + "/drive_c/".length).replace(/\//g, "\\");
  }
  return path.split("/").slice(-3).join("/");
}

export function DiscInstallerCard({
  inspection,
  launcherKind,
  prefix,
  runner,
  gameName,
  selectedExec,
  onPrefixResolved,
  onSelectInstalledExec,
  onNotify,
}: {
  inspection: DiscReleaseInspection;
  launcherKind: "wine" | "proton" | "umu";
  prefix: string;
  runner: string;
  gameName: string;
  selectedExec: string;
  onPrefixResolved: (prefixPath: string) => void;
  onSelectInstalledExec: (exePath: string) => void;
  onNotify: (title: string, text: string) => void;
}) {
  const { t } = useI18n();
  const [selectedDisc, setSelectedDisc] = useState(
    inspection.discImages[0]?.path ?? "",
  );
  const [selectedCrackDir, setSelectedCrackDir] = useState(
    inspection.crackDirs[0]?.path ?? "",
  );
  const [prepared, setPrepared] = useState<DiscPreparedResponse | null>(null);
  const [selectedInstaller, setSelectedInstaller] = useState("");
  const [prefixExes, setPrefixExes] = useState<string[]>([]);
  const [phase, setPhase] = useState<
    "idle" | "unpacking" | "installing" | "scanning" | "cracking"
  >("idle");

  useEffect(() => {
    setSelectedDisc((prev) =>
      inspection.discImages.some((d) => d.path === prev)
        ? prev
        : (inspection.discImages[0]?.path ?? ""),
    );
    setSelectedCrackDir((prev) =>
      inspection.crackDirs.some((c) => c.path === prev)
        ? prev
        : (inspection.crackDirs[0]?.path ?? ""),
    );
  }, [inspection]);

  const busy = phase !== "idle";

  const runInstallerExe = async (
    installerPath: string,
    effectivePrefix: string,
    beforeExes: string[],
  ) => {
    setPhase("installing");
    try {
      const found = await invokeOrFallback<string[]>(
        "disc_run_installer",
        {
          kind: launcherKind,
          prefix: effectivePrefix,
          runner,
          installerPath,
          beforeExes,
        },
        () => [],
      );
      setPrefixExes(found);
      if (found.length === 0) {
        onNotify(t("editor.discTitle"), t("editor.discNoPrefixExes"));
      }
    } catch (err) {
      onNotify(t("common.error"), String(err));
    } finally {
      setPhase("idle");
    }
  };

  const handleUnpackAndInstall = async () => {
    if (!selectedDisc || busy) return;
    setPhase("unpacking");
    try {
      const res = await invokeOrFallback<DiscPreparedResponse | null>(
        "disc_prepare_installer",
        {
          discPath: selectedDisc,
          kind: launcherKind,
          prefix: prefix.trim() || null,
          gameName: gameName.trim() || null,
        },
        () => null,
      );
      if (!res) {
        setPhase("idle");
        return;
      }
      setPrepared(res);
      if (res.prefixPath && res.prefixPath !== prefix.trim()) {
        onPrefixResolved(res.prefixPath);
      }
      const topInstaller = res.installerCandidates[0] ?? "";
      setSelectedInstaller(topInstaller);
      if (!topInstaller) {
        setPhase("idle");
        onNotify(t("editor.discTitle"), t("editor.discNoInstallerFound"));
        return;
      }
      await runInstallerExe(topInstaller, res.prefixPath, res.prefixExesBefore);
    } catch (err) {
      onNotify(t("common.error"), String(err));
      setPhase("idle");
    }
  };

  const handleScanPrefix = async () => {
    const pfx = (prepared?.prefixPath || prefix).trim();
    if (!pfx || busy) return;
    setPhase("scanning");
    try {
      const found = await invokeOrFallback<string[]>(
        "disc_scan_prefix_exes",
        {
          prefix: pfx,
          beforeExes: prepared?.prefixExesBefore ?? null,
        },
        () => [],
      );
      setPrefixExes(found);
      if (found.length === 0) {
        onNotify(t("editor.discTitle"), t("editor.discNoPrefixExes"));
      }
    } catch (err) {
      onNotify(t("common.error"), String(err));
    } finally {
      setPhase("idle");
    }
  };

  const handleApplyCrack = async () => {
    if (!selectedCrackDir || busy) return;
    const target = selectedExec.trim();
    const isCrackTarget =
      !target ||
      inspection.crackExecutables.includes(target) ||
      target.startsWith(selectedCrackDir);
    if (isCrackTarget) {
      onNotify(t("editor.discTitle"), t("editor.discSelectInstalledFirst"));
      return;
    }
    setPhase("cracking");
    try {
      const res = await invokeOrFallback<ApplyCrackResult | null>(
        "disc_apply_crack",
        {
          crackDir: selectedCrackDir,
          targetPath: target,
        },
        () => null,
      );
      if (res) {
        onNotify(
          t("editor.discTitle"),
          t("editor.discCrackApplied", {
            copied: res.copiedFiles.length,
            dir: res.targetDir,
            backedUp: res.backedUpFiles.length,
          }),
        );
      }
    } catch (err) {
      onNotify(t("common.error"), String(err));
    } finally {
      setPhase("idle");
    }
  };

  const activeCrack = inspection.crackDirs.find((c) => c.path === selectedCrackDir);
  const effectivePrefix = (prepared?.prefixPath || prefix).trim();

  return (
    <Box>
      <div className="mc-row mc-row--between" style={{ gap: 8, flexWrap: "wrap" }}>
        <SectionTitle>{t("editor.discTitle")}</SectionTitle>
        <div className="mc-row" style={{ gap: 6, flexWrap: "wrap" }}>
          {inspection.discImages.map((img) => (
            <StatusBadge key={img.path} tone="attention">
              {img.name} ({formatBytes(img.sizeBytes)})
            </StatusBadge>
          ))}
          {inspection.crackDirs.length > 0 && (
            <StatusBadge tone="accent">
              Crack ({inspection.crackDirs[0].files.length})
            </StatusBadge>
          )}
        </div>
      </div>

      <p className="mc-caption">
        {t("editor.discDetectedHint", { count: inspection.discImages.length })}
      </p>

      {inspection.discImages.length > 1 && (
        <div className="mch-field-col">
          <span className="mch-field-label">{t("editor.discImageLabel")}</span>
          <Select
            value={selectedDisc}
            options={inspection.discImages.map((img) => ({
              value: img.path,
              label: `${img.relativePath} (${formatBytes(img.sizeBytes)})`,
            }))}
            placeholder={t("editor.discImageLabel")}
            onChange={setSelectedDisc}
          />
        </div>
      )}

      <div className="mc-row" style={{ gap: 8, flexWrap: "wrap" }}>
        <Button kind="accent" disabled={busy || !selectedDisc} onClick={() => void handleUnpackAndInstall()}>
          {phase === "unpacking"
            ? t("editor.discUnpacking")
            : phase === "installing"
              ? t("editor.discRunningInstaller")
              : t("editor.discUnpackAndInstall")}
        </Button>

        {effectivePrefix && (
          <Button kind="ghost" disabled={busy} onClick={() => void handleScanPrefix()}>
            {t("editor.discScanPrefix")}
          </Button>
        )}

        {prepared?.extractDir && (
          <Button
            kind="ghost"
            onClick={() =>
              void invokeOrFallback("open_folder_path", { path: prepared.extractDir }, () => {})
            }
          >
            {t("editor.discOpenUnpacked")}
          </Button>
        )}
      </div>

      {prepared && prepared.installerCandidates.length > 0 && (
        <div className="mch-field-col" style={{ marginTop: 8 }}>
          <span className="mch-field-label">{t("editor.discInstallersLabel")}</span>
          <div className="mch-inline-field-row">
            <Select
              value={selectedInstaller}
              options={prepared.installerCandidates.map((p) => ({
                value: p,
                label: p.startsWith(prepared.extractDir)
                  ? p.slice(prepared.extractDir.length + 1)
                  : p.split("/").pop() || p,
              }))}
              placeholder={t("editor.discInstallersLabel")}
              onChange={setSelectedInstaller}
            />
            <Button
              kind="ghost"
              disabled={busy || !selectedInstaller}
              onClick={() =>
                void runInstallerExe(
                  selectedInstaller,
                  prepared.prefixPath,
                  prepared.prefixExesBefore,
                )
              }
            >
              {t("editor.discRunSelected")}
            </Button>
          </div>
        </div>
      )}

      {prefixExes.length > 0 && (
        <div className="mch-field-col" style={{ marginTop: 8 }}>
          <span className="mch-field-label">
            {t("editor.discPrefixExesLabel")} ({prefixExes.length})
          </span>
          <div className="mc-row" style={{ gap: 6, flexWrap: "wrap" }}>
            {prefixExes.slice(0, 12).map((exe) => {
              const active = selectedExec.trim() === exe;
              return (
                <Button
                  key={exe}
                  kind={active ? "accent" : "ghost"}
                  onClick={() => onSelectInstalledExec(exe)}
                >
                  {shortenPrefixExe(exe)}
                </Button>
              );
            })}
          </div>
        </div>
      )}

      {activeCrack && (
        <div
          className="mc-row mc-row--between"
          style={{ gap: 8, flexWrap: "wrap", marginTop: 8 }}
        >
          <span className="mc-caption">
            {t("editor.discCrackDetected", {
              dir: activeCrack.relativePath,
              count: activeCrack.files.length,
            })}
          </span>
          <Button kind="ghost" disabled={busy} onClick={() => void handleApplyCrack()}>
            {phase === "cracking" ? t("editor.discApplyingCrack") : t("editor.discApplyCrack")}
          </Button>
        </div>
      )}
    </Box>
  );
}
