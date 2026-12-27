import { useState } from "react";
import { CodeBox } from "../components/CodeBox";
import { Box, Button, Input, SectionTitle, StatusBadge } from "../mooncellar-ui";
import type { LegendGame, LegendaryStatus } from "../types";

export function LegendaryPage({
  available,
  status,
  signedIn,
  accountId,
  defaultDir,
  busy,
  onFetchGames,
  onFetchInfo,
  onAction,
  onOpenPackages,
  onCopy,
}: {
  available: boolean;
  status: LegendaryStatus;
  signedIn: boolean;
  accountId: string | null;
  defaultDir: string;
  busy: boolean;
  onFetchGames: (installed: boolean) => Promise<LegendGame[]>;
  onFetchInfo: (appName: string) => Promise<unknown>;
  onAction: (kind: string, appName?: string, path?: string) => void;
  onOpenPackages: () => void;
  onCopy: (text: string) => void;
}) {
  const [games, setGames] = useState<LegendGame[]>([]);
  const [installDir, setInstallDir] = useState(defaultDir);
  const [infoText, setInfoText] = useState<string | null>(null);

  const load = async (installed: boolean) => {
    const list = await onFetchGames(installed);
    setGames(list);
  };

  return (
    <Box>
      <div className="mc-row mc-row--between">
        <SectionTitle>Legendary (Epic Games)</SectionTitle>
        <div className="mc-row">
          <StatusBadge tone={available ? "positive" : "negative"}>
            {available ? "legendary найден" : "legendary не установлен"}
          </StatusBadge>
          {available && !status.inPath && (
            <StatusBadge tone="attention">вне PATH</StatusBadge>
          )}
          <StatusBadge tone={signedIn ? "positive" : "attention"}>
            {signedIn ? `Вход: ${accountId ?? "активен"}` : "Не авторизован"}
          </StatusBadge>
        </div>
      </div>

      {!available && (
        <div className="mc-row mc-row--between">
          <p className="mc-caption">
            Legendary не установлен. Установите его на вкладке «Пакеты» → «Инструменты».
          </p>
          <Button kind="ghost" onClick={onOpenPackages}>
            Перейти в «Пакеты»
          </Button>
        </div>
      )}

      <div className="mc-row">
        <Button kind="accent" onClick={() => load(true)} disabled={busy || !available}>
          Установленные игры
        </Button>
        <Button onClick={() => load(false)} disabled={busy || !available}>
          Вся библиотека
        </Button>
        <Button onClick={() => onAction("check_updates")} disabled={busy || !available}>
          Проверить обновления
        </Button>
        <Button onClick={() => onAction("upload_saves")} disabled={busy || !available}>
          Загрузить сейвы
        </Button>
        {!signedIn ? (
          <Button onClick={() => onAction("sign_in")} disabled={busy || !available}>
            Войти
          </Button>
        ) : (
          <Button kind="danger" onClick={() => onAction("sign_out")} disabled={busy || !available}>
            Выйти
          </Button>
        )}
      </div>

      <div className="mch-field-col">
        <span className="mch-field-label">Базовая папка установки</span>
        <Input value={installDir} onChange={setInstallDir} placeholder="/path/to/EpicGames" />
      </div>

      {games.length > 0 && (
        <div className="mch-list">
          {games.map((g) => (
            <div key={g.appName} className="mch-list-row">
              <div className="mch-list-row__main">
                <span className="mch-list-row__title">{g.appTitle}</span>
                <span className="mch-list-row__sub">{g.appName}</span>
              </div>
              <div className="mc-row">
                <Button
                  kind="accent"
                  onClick={() => onAction("install", g.appName, installDir)}
                  disabled={busy}
                >
                  Установить
                </Button>
                <Button onClick={() => onAction("update", g.appName)} disabled={busy}>
                  Обновить
                </Button>
                <Button onClick={() => onAction("verify", g.appName)} disabled={busy}>
                  Проверить
                </Button>
                <Button
                  onClick={async () => {
                    const data = await onFetchInfo(g.appName);
                    setInfoText(JSON.stringify(data, null, 2));
                  }}
                  disabled={busy}
                >
                  Инфо
                </Button>
                <Button kind="danger" onClick={() => onAction("uninstall", g.appName)} disabled={busy}>
                  Удалить
                </Button>
              </div>
            </div>
          ))}
        </div>
      )}

      {infoText && (
        <>
          <SectionTitle>Информация об игре</SectionTitle>
          <CodeBox value={infoText.slice(0, 2500)} onCopy={onCopy} />
        </>
      )}
    </Box>
  );
}
