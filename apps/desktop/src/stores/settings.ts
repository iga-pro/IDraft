import { createStore, useStore } from 'zustand';
import { detectLanguage, isLanguage, type Language } from '../i18n/detect';
import { isThemePref, type ThemePref } from '../theme/theme';
import type { Preset } from '../features/schematic/keymaps';

const isPreset = (v: unknown): v is Preset => v === 'blender' || v === 'kicad';

export interface Settings {
  theme: ThemePref;
  language: Language;
  firstRunAcknowledged: boolean;
  recentProjects: string[];
  /** Key set of the schematic editor. */
  schematicKeys: Preset;
}

export interface SettingsBackend {
  load(): Promise<Partial<Settings>>;
  save(s: Settings): Promise<void>;
}

export interface SettingsState extends Settings {
  loaded: boolean;
  load(): Promise<void>;
  setTheme(t: ThemePref): Promise<void>;
  setLanguage(l: Language): Promise<void>;
  acknowledgeFirstRun(): Promise<void>;
  addRecent(path: string): Promise<void>;
  removeRecent(path: string): Promise<void>;
  setSchematicKeys(p: Preset): Promise<void>;
}

const MAX_RECENT = 8;

export function createSettingsStore(backend: SettingsBackend, navLangs: readonly string[]) {
  const defaults: Settings = {
    theme: 'system',
    language: detectLanguage(navLangs),
    firstRunAcknowledged: false,
    recentProjects: [],
    schematicKeys: 'blender',
  };

  return createStore<SettingsState>()((set, get) => {
    const persist = async (patch: Partial<Settings>) => {
      set(patch);
      const { theme, language, firstRunAcknowledged, recentProjects, schematicKeys } = get();
      await backend.save({ theme, language, firstRunAcknowledged, recentProjects, schematicKeys });
    };

    return {
      ...defaults,
      loaded: false,
      async load() {
        const saved = await backend.load();
        set({
          theme: isThemePref(saved.theme) ? saved.theme : defaults.theme,
          language: isLanguage(saved.language) ? saved.language : defaults.language,
          firstRunAcknowledged: saved.firstRunAcknowledged === true,
          recentProjects: Array.isArray(saved.recentProjects)
            ? saved.recentProjects
                .filter((p): p is string => typeof p === 'string')
                .slice(0, MAX_RECENT)
            : [],
          schematicKeys: isPreset(saved.schematicKeys)
            ? saved.schematicKeys
            : defaults.schematicKeys,
          loaded: true,
        });
      },
      setTheme: (theme) => persist({ theme }),
      setLanguage: (language) => persist({ language }),
      acknowledgeFirstRun: () => persist({ firstRunAcknowledged: true }),
      addRecent: (path) =>
        persist({
          recentProjects: [path, ...get().recentProjects.filter((p) => p !== path)].slice(
            0,
            MAX_RECENT,
          ),
        }),
      removeRecent: (path) =>
        persist({ recentProjects: get().recentProjects.filter((p) => p !== path) }),
      setSchematicKeys: (schematicKeys) => persist({ schematicKeys }),
    };
  });
}

/** Settings persisted with the Tauri store plugin in `settings.json`. */
export function tauriBackend(): SettingsBackend {
  const storePromise = import('@tauri-apps/plugin-store').then((m) =>
    m.load('settings.json', { autoSave: false, defaults: {} }),
  );
  return {
    async load() {
      const store = await storePromise;
      const entries = await store.entries<unknown>();
      return Object.fromEntries(entries) as Partial<Settings>;
    },
    async save(s) {
      const store = await storePromise;
      for (const [k, v] of Object.entries(s)) await store.set(k, v);
      await store.save();
    },
  };
}

export type SettingsStore = ReturnType<typeof createSettingsStore>;

let appStore: SettingsStore | null = null;

export function settingsStore(): SettingsStore {
  appStore ??= createSettingsStore(tauriBackend(), navigator.languages ?? [navigator.language]);
  return appStore;
}

export function useSettings<T>(selector: (s: SettingsState) => T): T {
  return useStore(settingsStore(), selector);
}
