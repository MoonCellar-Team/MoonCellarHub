import { useState } from "react";
import { useI18n } from "../lib/i18n";
import { Box, Button, SectionTitle, StatusBadge } from "../mooncellar-ui";
import type { PackagesFile, ReleaseAsset } from "../types";

export function PackagesPage({
  packages,
  busy,
  onUpdateSettings,
  onInstallGit,
  onInstallLatest,
  onFetchReleases,
  onInstallRelease,
}: {
  packages: PackagesFile;
  busy: boolean;
  onUpdateSettings: () => void;
  onInstallGit: (name: string) => void;
  onInstallLatest: (name: string) => void;
  onFetchReleases: (name: string) => Promise<ReleaseAsset[]>;
  onInstallRelease: (name: string, asset: ReleaseAsset) => void;
}) {
  const { t } = useI18n();
  const [releases, setReleases] = useState<Record<string, ReleaseAsset[]>>({});

  const loadRel = async (name: string) => {
    const list = await onFetchReleases(name);
    setReleases((prev) => ({ ...prev, [name]: list }));
  };

  return (
    <Box>
      <div className="mc-row mc-row--between">
        <SectionTitle>{t("packages.catalogTitle")}</SectionTitle>
        <Button kind="accent" onClick={onUpdateSettings} disabled={busy}>
          {t("packages.updateSettings")}
        </Button>
      </div>

      <SectionTitle>{t("packages.releaseTitle")}</SectionTitle>
      <div className="mch-list">
        {Object.entries(packages.release).map(([name, pkg]) => (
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
                {t("packages.releasesBtn")}
              </Button>
              <Button kind="accent" onClick={() => onInstallLatest(name)} disabled={busy}>
                {t("packages.installLatest")}
              </Button>
            </div>
          </div>
        ))}
      </div>

      <SectionTitle>{t("packages.gitTitle")}</SectionTitle>
      <div className="mch-list">
        {Object.entries(packages.git).map(([name, pkg]) => (
          <div key={name} className="mch-list-row">
            <div className="mch-list-row__main">
              <span className="mch-list-row__title">{name}</span>
              <span className="mch-list-row__sub">{pkg.url}</span>
            </div>
            <Button onClick={() => onInstallGit(name)} disabled={busy}>
              {t("packages.installFromGit")}
            </Button>
          </div>
        ))}
      </div>
    </Box>
  );
}
