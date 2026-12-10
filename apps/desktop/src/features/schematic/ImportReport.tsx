import { useTranslation } from 'react-i18next';
import { create } from 'zustand';
import { Button } from '../../components/Button';
import { Dialog } from '../../components/Dialog';
import type { ImportReport } from '../../lib/ipc';

/** The report of the last import, until the person closes it. */
export const useImportReport = create<{ report: ImportReport | null }>()(() => ({
  report: null,
}));

export function showImportReport(report: ImportReport): void {
  useImportReport.setState({ report });
}

/** What a KiCad import brought in, and what it left out. */
export function ImportReportDialog({
  report,
  onClose,
}: {
  report: ImportReport | null;
  onClose(): void;
}) {
  const { t } = useTranslation();
  if (!report) return null;
  const clean =
    report.skipped.length === 0 &&
    report.duplicated_sheets.length === 0 &&
    report.warnings.length === 0;
  return (
    <Dialog
      open
      title={t('schematic.import.title')}
      onClose={onClose}
      testId="import-report"
      width="max-w-lg"
      actions={
        <Button variant="primary" onClick={onClose}>
          {t('actions.close')}
        </Button>
      }
    >
      <div className="flex max-h-[60vh] flex-col gap-3 overflow-y-auto text-[13px]">
        <p className="text-ink">
          {t('schematic.import.summary', {
            sheets: report.sheets,
            symbols: report.symbols,
            wires: report.wires,
          })}
        </p>
        {clean && <p>{t('schematic.import.clean')}</p>}
        {report.skipped.length > 0 && (
          <section className="flex flex-col gap-1">
            <h3 className="text-xs font-semibold text-ink">{t('schematic.import.skipped')}</h3>
            <ul className="flex flex-col gap-1">
              {report.skipped.map((s, i) => (
                <li key={i} className="flex flex-col">
                  <span className="text-ink">{s.file}</span>
                  <span className="text-xs">
                    {t('schematic.import.skippedItem', { kind: s.kind, count: s.count })}
                    {s.note ? ` — ${s.note}` : ''}
                  </span>
                </li>
              ))}
            </ul>
          </section>
        )}
        {report.duplicated_sheets.length > 0 && (
          <section className="flex flex-col gap-1">
            <h3 className="text-xs font-semibold text-ink">{t('schematic.import.duplicated')}</h3>
            <ul className="flex flex-col gap-0.5">
              {report.duplicated_sheets.map((d) => (
                <li key={d.file}>
                  {t('schematic.import.copies', { file: d.file, count: d.copies })}
                </li>
              ))}
            </ul>
          </section>
        )}
        {report.warnings.length > 0 && (
          <section className="flex flex-col gap-1">
            <h3 className="text-xs font-semibold text-ink">{t('schematic.import.warnings')}</h3>
            <ul className="flex list-disc flex-col gap-0.5 pl-4">
              {report.warnings.map((w, i) => (
                <li key={i}>{w}</li>
              ))}
            </ul>
          </section>
        )}
      </div>
    </Dialog>
  );
}
