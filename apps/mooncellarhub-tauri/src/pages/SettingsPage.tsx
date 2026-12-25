import { Box, Button, SectionTitle, StatusBadge, ToggleSwitch } from "../mooncellar-ui";
import type { TrayStatus } from "../types";

export function SettingsPage({
  dataDir,
  gpu,
  tray,
  isTauri,
  onSetCloseToTray,
  onQuit,
  onCopy,
  onBack,
}: {
  dataDir: string;
  gpu: string;
  tray: TrayStatus;
  isTauri: boolean;
  onSetCloseToTray: (closeToTray: boolean) => void;
  onQuit: () => void;
  onCopy: (text: string) => void;
  onBack: () => void;
}) {
  const exitOnClose = !tray.closeToTray;

  return (
    <>
      <Box>
        <div className="mc-row mc-row--between">
          <SectionTitle>Настройки программы</SectionTitle>
          <Button kind="ghost" onClick={onBack}>
            Назад
          </Button>
        </div>

        <div className="mc-row mc-row--between">
          <span className="mch-list-row__title">Закрытие окна и системный трей</span>
          <StatusBadge tone={tray.available ? "positive" : "attention"}>
            {tray.available ? "Системный трей активен" : "Системный трей недоступен"}
          </StatusBadge>
        </div>

        <ToggleSwitch
          label="Полностью закрывать приложение при нажатии на крестик (вместо сворачивания в трей)"
          checked={exitOnClose}
          onChange={(nextExitOnClose) => onSetCloseToTray(!nextExitOnClose)}
        />

        <p className="mc-caption">
          {!tray.available
            ? "Системный трей недоступен в текущем окружении, поэтому закрытие окна всегда завершает программу. Выбранный режим сохраняется в app_config.json для сессий с треем."
            : exitOnClose
              ? "Сейчас нажатие на крестик полностью завершает работу MoonCellarHub и убирает иконку из трея."
              : "Сейчас нажатие на крестик закрывает окно, а иконка MoonCellarHub остаётся в системном трее. Полностью выйти можно через пункт «Выход» в меню трея или кнопку ниже."}
        </p>

        {isTauri && (
          <div className="mc-row">
            <Button kind="danger" onClick={onQuit}>
              Выйти из программы
            </Button>
          </div>
        )}
      </Box>

      <Box>
        <SectionTitle>Данные и система</SectionTitle>
        <div className="mch-list">
          <div className="mch-list-row">
            <div className="mch-list-row__main">
              <span className="mch-list-row__title">Каталог данных</span>
              <span className="mch-list-row__sub">{dataDir}</span>
            </div>
            <Button kind="ghost" onClick={() => onCopy(dataDir)}>
              Копировать путь
            </Button>
          </div>
          <div className="mch-list-row">
            <div className="mch-list-row__main">
              <span className="mch-list-row__title">Видеокарта</span>
              <span className="mch-list-row__sub">{gpu}</span>
            </div>
          </div>
        </div>
      </Box>
    </>
  );
}
