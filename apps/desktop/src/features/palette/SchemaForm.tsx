import { open as openDialog, save as saveDialog } from '@tauri-apps/plugin-dialog';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Button } from '../../components/Button';
import { coerceParams, type Field } from './schemaFields';

function useFieldLabel() {
  const { t } = useTranslation();
  return (name: string) => t(`params.${name}`, { defaultValue: name });
}

export function SchemaForm(props: {
  commandId: string;
  fields: Field[];
  onSubmit(params: Record<string, unknown>): void;
  onCancel(): void;
}) {
  const { t } = useTranslation();
  const label = useFieldLabel();
  const [raw, setRaw] = useState<Record<string, string | boolean>>({});
  const [error, setError] = useState<{ field: string; reason: string } | null>(null);
  const savesFile = /save|export/.test(props.commandId);

  const browse = async (name: string) => {
    const picked = savesFile
      ? await saveDialog({ filters: [{ name: t('project.fileFilter'), extensions: ['idraft'] }] })
      : await openDialog({
          multiple: false,
          filters: [{ name: t('project.fileFilter'), extensions: ['idraft'] }],
        });
    if (typeof picked === 'string') setRaw((r) => ({ ...r, [name]: picked }));
  };

  const submit = (e: React.FormEvent) => {
    e.preventDefault();
    const r = coerceParams(props.fields, raw);
    if (!r.ok) setError({ field: r.field, reason: r.reason });
    else props.onSubmit(r.params);
  };

  return (
    <form onSubmit={submit} className="space-y-3.5 p-4" data-testid="palette-form">
      {props.fields.map((f, i) => (
        <div key={f.name}>
          <label className="mb-1 flex items-baseline gap-2 text-[13px] font-medium text-ink">
            {label(f.name)}
            {!f.required && (
              <span className="text-xs font-normal text-ink-faint">{t('palette.optional')}</span>
            )}
          </label>
          {f.type === 'boolean' ? (
            <input
              type="checkbox"
              checked={raw[f.name] === true}
              onChange={(e) => setRaw((r) => ({ ...r, [f.name]: e.target.checked }))}
            />
          ) : (
            <div className="flex gap-2">
              <input
                autoFocus={i === 0}
                data-testid={`param-${f.name}`}
                inputMode={f.type === 'integer' || f.type === 'number' ? 'decimal' : undefined}
                value={typeof raw[f.name] === 'string' ? (raw[f.name] as string) : ''}
                onChange={(e) => setRaw((r) => ({ ...r, [f.name]: e.target.value }))}
                className={`h-9 min-w-0 flex-1 rounded-md border bg-surface px-2.5 text-ink outline-none focus:border-gold ${
                  error?.field === f.name ? 'border-danger' : 'border-line'
                } ${f.type === 'path' ? 'font-mono text-[13px]' : ''}`}
              />
              {f.type === 'path' && (
                <Button onClick={() => browse(f.name)}>{t('palette.browse')}</Button>
              )}
            </div>
          )}
          {f.description && <p className="mt-1 text-xs text-ink-faint">{f.description}</p>}
          {error?.field === f.name && (
            <p className="mt-1 text-xs text-danger">{t(`palette.invalid.${error.reason}`)}</p>
          )}
        </div>
      ))}
      <div className="flex justify-end gap-2 pt-1">
        <Button variant="ghost" onClick={props.onCancel}>
          {t('actions.cancel')}
        </Button>
        <Button variant="primary" type="submit" data-testid="palette-run">
          {t('palette.run')}
        </Button>
      </div>
    </form>
  );
}
