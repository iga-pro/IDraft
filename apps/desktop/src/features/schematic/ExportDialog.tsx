import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Button } from '../../components/Button';
import { Dialog } from '../../components/Dialog';

export interface ExportOptions {
  format: 'pdf' | 'svg';
  /** Sheets to include; `null` for every sheet (PDF only). */
  sheets: string[] | null;
  monochrome: boolean;
}

/** Chooses what to export; the file is asked for afterwards. */
export function ExportDialog({
  open,
  current,
  onClose,
  onExport,
}: {
  open: boolean;
  /** The shown sheet. */
  current: string | null;
  onClose(): void;
  onExport(options: ExportOptions): void;
}) {
  const { t } = useTranslation();
  const [format, setFormat] = useState<'pdf' | 'svg'>('pdf');
  const [onlyShown, setOnlyShown] = useState(false);
  const [monochrome, setMonochrome] = useState(false);
  const pdf = format === 'pdf';

  const submit = () =>
    onExport({
      format,
      sheets: pdf && !onlyShown ? null : current ? [current] : null,
      monochrome: pdf && monochrome,
    });

  const option = (checked: boolean, onChange: () => void, label: string, name: string) => (
    <label className="flex items-center gap-2 text-[13px] text-ink">
      <input type="radio" name={name} checked={checked} onChange={onChange} />
      {label}
    </label>
  );

  return (
    <Dialog
      open={open}
      title={t('schematic.export.title')}
      onClose={onClose}
      testId="export-dialog"
      actions={
        <>
          <Button onClick={onClose}>{t('actions.cancel')}</Button>
          <Button variant="primary" onClick={submit}>
            {t('schematic.export.run')}
          </Button>
        </>
      }
    >
      <div className="flex flex-col gap-4">
        <fieldset className="flex flex-col gap-1.5">
          <legend className="mb-1 text-xs text-ink-faint">{t('schematic.export.format')}</legend>
          {option(pdf, () => setFormat('pdf'), t('schematic.export.pdf'), 'format')}
          {option(!pdf, () => setFormat('svg'), t('schematic.export.svg'), 'format')}
        </fieldset>
        {pdf && (
          <>
            <fieldset className="flex flex-col gap-1.5">
              <legend className="mb-1 text-xs text-ink-faint">{t('schematic.export.pages')}</legend>
              {option(!onlyShown, () => setOnlyShown(false), t('schematic.export.all'), 'pages')}
              {option(onlyShown, () => setOnlyShown(true), t('schematic.export.current'), 'pages')}
            </fieldset>
            <label className="flex items-center gap-2 text-[13px] text-ink">
              <input
                type="checkbox"
                checked={monochrome}
                onChange={(e) => setMonochrome(e.target.checked)}
              />
              {t('schematic.export.monochrome')}
            </label>
          </>
        )}
      </div>
    </Dialog>
  );
}
