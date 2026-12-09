import { ArrowLeft, Bot, CornerDownLeft, Search } from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { listCommands, type CommandInfo } from '../../lib/ipc';
import { projectStore } from '../../stores/project';
import { settingsStore } from '../../stores/settings';
import { projectActions } from '../project/useProjectActions';
import { fieldsFromSchema, type Field } from './schemaFields';
import { SchemaForm } from './SchemaForm';
import { searchCommands, type PaletteItem } from './search';

/** Commands that replace the open project: ask about unsaved changes first. */
const REPLACES_PROJECT = new Set(['project_new', 'project_open']);

interface Entry extends PaletteItem {
  /** Null for interface actions, which are not registry commands. */
  info: CommandInfo | null;
  fields: Field[] | null;
  run?: () => void;
}

/** An action of the window itself (opens a dialog), listed with the commands. */
export interface UiAction {
  id: string;
  title: string;
  description: string;
  run(): void;
}

type View =
  | { kind: 'list' }
  | { kind: 'form'; entry: Entry }
  | { kind: 'result'; entry: Entry; result: unknown };

export function CommandPalette({
  open,
  onClose,
  uiActions = [],
}: {
  open: boolean;
  onClose(): void;
  uiActions?: UiAction[];
}) {
  // Mounting fresh on every open resets the query, selection and view.
  return open ? <PaletteBody onClose={onClose} uiActions={uiActions} /> : null;
}

function PaletteBody({ onClose, uiActions }: { onClose(): void; uiActions: UiAction[] }) {
  const { t, i18n } = useTranslation();
  const [commands, setCommands] = useState<CommandInfo[]>([]);
  const [query, setQuery] = useState('');
  const [active, setActive] = useState(0);
  const [view, setView] = useState<View>({ kind: 'list' });

  useEffect(() => {
    listCommands().then(setCommands);
  }, []);

  const entries: Entry[] = useMemo(
    () => [
      ...uiActions.map((a) => ({ ...a, info: null, fields: [] })),
      ...commands.map((info) => ({
        id: info.id,
        title: t(`commands.${info.id}.title`, { defaultValue: info.id }),
        description: t(`commands.${info.id}.description`, { defaultValue: info.description }),
        info,
        fields: fieldsFromSchema(info.params_schema),
      })),
    ],
    // Titles depend on the language.
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [commands, uiActions, i18n.language],
  );
  const results = searchCommands(entries, query) as Entry[];

  const execute = async (entry: Entry, params: Record<string, unknown>) => {
    if (!entry.info) {
      onClose();
      entry.run?.();
      return;
    }
    if (REPLACES_PROJECT.has(entry.id) && !(await projectActions.confirmDiscard())) return;
    const r = await projectStore().getState().run(entry.id, params);
    if (!r.ok) return;
    const path = (r.value as { path?: unknown } | null)?.path ?? params.path;
    if (typeof path === 'string' && (entry.id === 'project_open' || entry.id === 'project_save')) {
      await settingsStore().getState().addRecent(path);
    }
    if (entry.info.kind === 'query' || entry.info.kind === 'library_query')
      setView({ kind: 'result', entry, result: r.value });
    else onClose();
  };

  const choose = (entry: Entry | undefined) => {
    if (!entry || entry.fields === null) return;
    if (entry.fields.length === 0) void execute(entry, {});
    else setView({ kind: 'form', entry });
  };

  return (
    <div
      className="fixed inset-0 z-50 flex justify-center bg-black/25 pt-[12vh]"
      onMouseDown={(e) => e.target === e.currentTarget && onClose()}
    >
      <div
        role="dialog"
        aria-modal="true"
        data-testid="palette"
        className="h-fit w-full max-w-xl overflow-hidden rounded-xl border border-line bg-surface shadow-2xl"
        onKeyDown={(e) => {
          if (e.key === 'Escape') {
            e.stopPropagation();
            if (view.kind === 'list') onClose();
            else setView({ kind: 'list' });
          }
        }}
      >
        {view.kind === 'list' ? (
          <>
            <div className="flex items-center gap-2.5 border-b border-line px-4">
              <Search size={16} className="text-ink-faint" />
              <input
                autoFocus
                data-testid="palette-input"
                value={query}
                placeholder={t('palette.placeholder')}
                onChange={(e) => {
                  setQuery(e.target.value);
                  setActive(0);
                }}
                onKeyDown={(e) => {
                  if (e.key === 'ArrowDown') {
                    e.preventDefault();
                    setActive((a) => Math.min(a + 1, results.length - 1));
                  } else if (e.key === 'ArrowUp') {
                    e.preventDefault();
                    setActive((a) => Math.max(a - 1, 0));
                  } else if (e.key === 'Enter') {
                    e.preventDefault();
                    choose(results[active]);
                  }
                }}
                className="h-12 flex-1 bg-transparent text-[15px] text-ink outline-none placeholder:text-ink-faint"
              />
            </div>
            <ul className="max-h-[50vh] overflow-y-auto py-1.5">
              {results.length === 0 && (
                <li className="px-4 py-6 text-center text-ink-faint">{t('palette.empty')}</li>
              )}
              {results.map((entry, i) => (
                <li key={entry.id}>
                  <button
                    type="button"
                    data-testid={`palette-item-${entry.id}`}
                    onMouseEnter={() => setActive(i)}
                    onClick={() => choose(entry)}
                    disabled={entry.fields === null}
                    className={`flex w-full items-center gap-3 px-4 py-2 text-left ${
                      i === active ? 'bg-mask-soft' : ''
                    } disabled:cursor-default`}
                  >
                    <div className="min-w-0 flex-1">
                      <div className="truncate text-ink">{entry.title}</div>
                      <div className="truncate text-xs text-ink-faint">{entry.description}</div>
                    </div>
                    {entry.fields === null ? (
                      <span className="flex items-center gap-1 text-xs text-ink-faint">
                        <Bot size={13} />
                        {t('palette.mcpOnly')}
                      </span>
                    ) : (
                      entry.info && (
                        <code className="font-mono text-[11px] text-ink-faint">{entry.id}</code>
                      )
                    )}
                    {i === active && entry.fields !== null && (
                      <CornerDownLeft size={13} className="text-ink-faint" />
                    )}
                  </button>
                </li>
              ))}
            </ul>
          </>
        ) : (
          <>
            <div className="flex items-center gap-2 border-b border-line px-3 py-2.5">
              <button
                type="button"
                aria-label={t('palette.back')}
                onClick={() => setView({ kind: 'list' })}
                className="rounded p-1 text-ink-faint hover:bg-raised hover:text-ink"
              >
                <ArrowLeft size={16} />
              </button>
              <span className="font-medium">{view.entry.title}</span>
            </div>
            {view.kind === 'form' ? (
              <SchemaForm
                commandId={view.entry.id}
                fields={view.entry.fields ?? []}
                onSubmit={(p) => void execute(view.entry, p)}
                onCancel={() => setView({ kind: 'list' })}
              />
            ) : (
              <pre
                data-testid="palette-result"
                className="max-h-[50vh] overflow-auto p-4 font-mono text-xs text-ink-soft select-text"
              >
                {JSON.stringify(view.result, null, 2)}
              </pre>
            )}
          </>
        )}
      </div>
    </div>
  );
}
