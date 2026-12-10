import { useTranslation } from 'react-i18next';
import { Button } from '../../components/Button';
import { Dialog } from '../../components/Dialog';
import { LANGUAGES } from '../../i18n/detect';
import { useSettings } from '../../stores/settings';
import { THEME_PREFS, type ThemePref } from '../../theme/theme';
import { AgentsSection } from './AgentsSection';
import { LibrariesSection } from './LibrariesSection';

const themeKey: Record<ThemePref, string> = {
  system: 'settings.themeSystem',
  light: 'settings.themeLight',
  dark: 'settings.themeDark',
};

export function SettingsDialog({ open, onClose }: { open: boolean; onClose(): void }) {
  const { t } = useTranslation();
  const theme = useSettings((s) => s.theme);
  const language = useSettings((s) => s.language);
  const setTheme = useSettings((s) => s.setTheme);
  const setLanguage = useSettings((s) => s.setLanguage);
  const keys = useSettings((s) => s.schematicKeys);
  const setKeys = useSettings((s) => s.setSchematicKeys);

  return (
    <Dialog
      open={open}
      title={t('settings.title')}
      onClose={onClose}
      testId="settings-dialog"
      width="max-w-lg"
      actions={
        <Button variant="primary" onClick={onClose}>
          {t('actions.close')}
        </Button>
      }
    >
      <div className="space-y-5 text-ink">
        <fieldset>
          <legend className="mb-2 text-[13px] font-medium text-ink-soft">
            {t('settings.theme')}
          </legend>
          <div className="inline-flex rounded-lg border border-line bg-raised p-0.5">
            {THEME_PREFS.map((p) => (
              <button
                key={p}
                type="button"
                data-testid={`theme-${p}`}
                aria-pressed={theme === p}
                onClick={() => setTheme(p)}
                className={`rounded-md px-3 py-1.5 text-[13px] ${
                  theme === p
                    ? 'bg-surface font-medium text-ink shadow-sm'
                    : 'text-ink-soft hover:text-ink'
                }`}
              >
                {t(themeKey[p])}
              </button>
            ))}
          </div>
        </fieldset>
        <fieldset>
          <legend className="mb-2 text-[13px] font-medium text-ink-soft">
            {t('settings.language')}
          </legend>
          <div className="flex flex-col gap-1">
            {LANGUAGES.map((l) => (
              <label
                key={l}
                className="flex cursor-pointer items-center gap-2.5 rounded-md px-2 py-1.5 hover:bg-raised"
              >
                <input
                  type="radio"
                  name="language"
                  data-testid={`language-${l}`}
                  checked={language === l}
                  onChange={() => setLanguage(l)}
                  className="accent-[var(--color-mask)]"
                />
                {t(`languages.${l}`)}
              </label>
            ))}
          </div>
        </fieldset>
        <fieldset>
          <legend className="mb-2 text-[13px] font-medium text-ink-soft">
            {t('settings.schematicKeys')}
          </legend>
          <div className="inline-flex rounded-lg border border-line bg-raised p-0.5">
            {(['blender', 'kicad'] as const).map((p) => (
              <button
                key={p}
                type="button"
                data-testid={`keys-${p}`}
                aria-pressed={keys === p}
                onClick={() => void setKeys(p)}
                className={`rounded-md px-3 py-1.5 text-[13px] ${
                  keys === p
                    ? 'bg-surface font-medium text-ink shadow-sm'
                    : 'text-ink-soft hover:text-ink'
                }`}
              >
                {t(p === 'blender' ? 'settings.keysBlender' : 'settings.keysKicad')}
              </button>
            ))}
          </div>
        </fieldset>
        <AgentsSection />
        <LibrariesSection />
      </div>
    </Dialog>
  );
}
