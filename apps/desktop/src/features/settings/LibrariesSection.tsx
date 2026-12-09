import { ArrowUpCircle, Download, FolderPlus, HardDrive, RotateCw, Trash2 } from 'lucide-react';
import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Button, IconButton } from '../../components/Button';
import { ExternalLink } from '../../components/ExternalLink';
import type { SourceInfo } from '../../lib/ipc';
import { libraryStore, useLibrary } from '../../stores/library';
import { KICAD_LICENSE_URL } from '../library/EmptyLibraries';
import { pickLibraryFolder } from '../library/LibraryView';

function SourceRow({ s }: { s: SourceInfo }) {
  const { t, i18n } = useTranslation();
  const [confirming, setConfirming] = useState(false);
  const store = libraryStore();
  const n = (x: number) => x.toLocaleString(i18n.language);
  const where = s.kind === 'official' ? s.version : s.path;
  return (
    <li data-testid="source-row" className="py-2.5">
      <div className="flex items-start gap-2">
        <div className="min-w-0 flex-1">
          <div className="flex flex-wrap items-center gap-x-2">
            <span className="font-medium text-ink">{s.label}</span>
            {s.state !== 'ready' && (
              <span
                className={`rounded px-1.5 text-[11px] font-medium ${
                  s.state === 'indexing' ? 'bg-mask-soft text-mask' : 'bg-danger-soft text-danger'
                }`}
              >
                {t(`settings.libraries.state.${s.state}`)}
              </span>
            )}
          </div>
          <div className="truncate text-xs text-ink-faint" title={where ?? undefined}>
            {t(`settings.libraries.kind.${s.kind}`)}
            {where && s.kind !== 'official' ? <span className="font-mono"> {where}</span> : null}
          </div>
          <div className="text-xs text-ink-soft">
            {t('settings.libraries.counts', { symbols: n(s.symbols), footprints: n(s.footprints) })}
          </div>
        </div>
        {s.update_available && (
          <Button
            size="sm"
            variant="primary"
            data-testid="source-update"
            icon={<ArrowUpCircle size={14} />}
            onClick={() => void store.getState().install(s.update_available!)}
          >
            {t('settings.libraries.update', { version: s.update_available })}
          </Button>
        )}
        <IconButton
          label={t('settings.libraries.refresh')}
          data-testid="source-refresh"
          disabled={s.state === 'indexing'}
          icon={<RotateCw size={15} />}
          onClick={() => void store.getState().refreshSource(s.id)}
        />
        <IconButton
          label={t('settings.libraries.remove')}
          data-testid="source-remove"
          icon={<Trash2 size={15} />}
          onClick={() => setConfirming(true)}
        />
      </div>
      {confirming && (
        <div className="mt-2 flex flex-wrap items-center gap-2 rounded-md bg-danger-soft px-3 py-2 text-[13px] text-ink">
          <span className="flex-1">
            {t('settings.libraries.removeQuestion', { label: s.label })}
          </span>
          <Button size="sm" onClick={() => setConfirming(false)}>
            {t('settings.libraries.removeCancel')}
          </Button>
          <Button
            size="sm"
            variant="danger"
            data-testid="source-remove-confirm"
            onClick={async () => {
              setConfirming(false);
              await store.getState().remove(s.id);
            }}
          >
            {t('settings.libraries.removeConfirm')}
          </Button>
        </div>
      )}
    </li>
  );
}

/** Settings → Libraries: where parts come from. */
export function LibrariesSection() {
  const { t } = useTranslation();
  const store = libraryStore();
  const overview = useLibrary((s) => s.overview);

  useEffect(() => {
    void store.getState().refresh();
  }, [store]);

  if (!overview) return null;
  const sources = overview.sources;
  const official = sources.find((s) => s.kind === 'official');
  const known = new Set(sources.map((s) => s.path));
  const kicads = overview.detected_kicad.filter((p) => !known.has(p));
  const busy = overview.jobs.some((j) => j.state === 'queued' || j.state === 'running');
  const lastSkipped = [...overview.jobs]
    .reverse()
    .find((j) => j.state === 'done' && j.skipped.length > 0);

  return (
    <fieldset data-testid="libraries-section">
      <legend className="mb-1 text-[13px] font-medium text-ink-soft">
        {t('settings.libraries.title')}
      </legend>
      {sources.length === 0 ? (
        <p className="py-2 text-[13px] text-ink-faint">{t('settings.libraries.empty')}</p>
      ) : (
        <ul className="divide-y divide-line">
          {sources.map((s) => (
            <SourceRow key={s.id} s={s} />
          ))}
        </ul>
      )}
      <div className="mt-2 flex flex-wrap gap-2">
        {!official && (
          <Button
            size="sm"
            variant="primary"
            data-testid="settings-install-official"
            disabled={busy}
            icon={<Download size={14} />}
            onClick={() => void store.getState().install()}
          >
            {t('settings.libraries.installOfficial')}
          </Button>
        )}
        {kicads.map((p) => (
          <Button
            key={p}
            size="sm"
            icon={<HardDrive size={14} />}
            onClick={() => void store.getState().addFolder(p)}
          >
            {t('settings.libraries.useKicad', { path: p })}
          </Button>
        ))}
        <Button
          size="sm"
          data-testid="settings-add-folder"
          icon={<FolderPlus size={14} />}
          onClick={() => void pickLibraryFolder()}
        >
          {t('settings.libraries.addFolder')}
        </Button>
      </div>
      {lastSkipped && (
        <details className="mt-3 text-xs text-ink-soft">
          <summary className="cursor-pointer">
            {t('settings.libraries.skipped', { count: lastSkipped.skipped.length })}
          </summary>
          <ul className="mt-1 max-h-32 space-y-0.5 overflow-y-auto font-mono">
            {lastSkipped.skipped.map((f) => (
              <li key={f.path} title={f.error}>
                {f.path}: {f.error}
              </li>
            ))}
          </ul>
        </details>
      )}
      <p
        data-testid="models-dir"
        className="mt-3 truncate text-xs text-ink-faint"
        title={overview.models_dir}
      >
        {t('settings.libraries.modelsDir', { path: overview.models_dir })}
      </p>
      <details data-testid="library-license" className="mt-2 text-xs text-ink-soft">
        <summary className="cursor-pointer">{t('settings.libraries.license')}</summary>
        {official?.license ? (
          <pre className="mt-1 max-h-48 overflow-y-auto font-sans whitespace-pre-wrap select-text">
            {official.license}
          </pre>
        ) : (
          <p className="mt-1">
            {t('library.licenseLine')}{' '}
            <ExternalLink href={KICAD_LICENSE_URL}>{t('library.licenseLink')}</ExternalLink>
          </p>
        )}
      </details>
    </fieldset>
  );
}
