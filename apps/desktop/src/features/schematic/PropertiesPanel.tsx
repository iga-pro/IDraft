import { useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { executeCommand, isCoreError } from '../../lib/ipc';
import { useSchematic } from '../../stores/schematic';
import { pushToast } from '../../stores/toasts';

type Execute = (id: string, params: object) => Promise<unknown>;

interface Got {
  id: string;
  type: string;
  entity: { fields?: { key: string; value: string }[]; text?: string };
}

/** Asks the panel to put the cursor in the Value field (F2 on the canvas). */
export const EDIT_FIELD_EVENT = 'idraft:edit-field';

/** One text field that sends its value when Enter is pressed or it loses focus. */
function Field({
  id,
  label,
  value,
  onCommit,
}: {
  id: string;
  label: string;
  value: string;
  onCommit(v: string): void;
}) {
  // The panel gives each value its own key: a new value starts a fresh field.
  const [text, setText] = useState(value);
  const commit = () => {
    if (text !== value) onCommit(text);
  };
  return (
    <label className="flex flex-col gap-1" htmlFor={id}>
      <span className="text-xs text-ink-faint">{label}</span>
      <input
        id={id}
        value={text}
        onChange={(e) => setText(e.target.value)}
        onBlur={commit}
        onKeyDown={(e) => {
          if (e.key === 'Enter') commit();
          if (e.key === 'Escape') setText(value);
          e.stopPropagation();
        }}
        className="rounded-md border border-line bg-raised px-2 py-1 text-[13px] text-ink outline-none focus:border-mask"
      />
    </label>
  );
}

/**
 * Fields of the selected object, editable in place: a part's reference,
 * value, footprint and the rest; a label's net name.
 */
export function PropertiesPanel({ execute = executeCommand }: { execute?: Execute }) {
  const { t } = useTranslation();
  const selection = useSchematic((s) => s.selection);
  const version = useSchematic((s) => s.version);
  const [got, setGot] = useState<Got | null>(null);
  const panel = useRef<HTMLElement>(null);
  const only = selection.size === 1 ? [...selection][0] : null;

  useEffect(() => {
    if (!only) return;
    let live = true;
    execute('sch_get', { id: only })
      .then((g) => live && setGot(g as Got))
      .catch(() => live && setGot(null));
    return () => {
      live = false;
    };
  }, [only, version, execute]);

  useEffect(() => {
    const onEdit = () => {
      const input = panel.current?.querySelector<HTMLInputElement>('#prop-Value');
      input?.focus();
      input?.select();
    };
    window.addEventListener(EDIT_FIELD_EVENT, onEdit);
    return () => window.removeEventListener(EDIT_FIELD_EVENT, onEdit);
  }, []);

  const send = (id: string, params: object) =>
    execute(id, params).catch((e: unknown) =>
      pushToast({
        kind: 'error',
        key: 'schematic.commandFailed',
        detail: isCoreError(e) ? e.message : String(e),
      }),
    );

  let body;
  if (selection.size > 1) {
    body = <p>{t('schematic.props.many', { count: selection.size })}</p>;
  } else if (!only) {
    body = <p>{t('schematic.props.none')}</p>;
  } else if (!got || got.id !== only) {
    body = <p>{t('schematic.props.loading')}</p>;
  } else {
    const kind = t(`schematic.kind.${got.type}`, { defaultValue: got.type });
    body = (
      <div className="flex flex-col gap-3">
        <p className="text-[13px] font-medium text-ink">{kind}</p>
        {got.type === 'symbol' &&
          (got.entity.fields ?? []).map((f) => (
            <Field
              key={`${got.id}:${f.key}:${f.value}`}
              id={`prop-${f.key}`}
              label={f.key}
              value={f.value}
              onCommit={(value) => send('sch_set_property', { id: got.id, key: f.key, value })}
            />
          ))}
        {got.type === 'label' && (
          <Field
            key={`${got.id}:${got.entity.text}`}
            id="prop-text"
            label={t('schematic.props.netName')}
            value={got.entity.text ?? ''}
            onCommit={(text) => send('sch_set_label', { id: got.id, text })}
          />
        )}
      </div>
    );
  }

  return (
    <aside
      ref={panel}
      data-testid="properties"
      aria-label={t('schematic.props.title')}
      className="flex w-64 shrink-0 flex-col gap-3 overflow-y-auto border-l border-line bg-surface p-4 text-[13px] text-ink-soft"
    >
      <h2 className="text-[13px] font-semibold text-ink">{t('schematic.props.title')}</h2>
      {body}
    </aside>
  );
}
