import { describe, expect, it } from 'vitest';
import { createSettingsStore, type Settings, type SettingsBackend } from './settings';

function memoryBackend(initial: Partial<Settings> = {}) {
  let saved: Partial<Settings> = { ...initial };
  const backend: SettingsBackend = {
    load: async () => ({ ...saved }),
    save: async (s) => {
      saved = { ...s };
    },
  };
  return { backend, saved: () => saved };
}

describe('settings store', () => {
  it('uses defaults before and after loading an empty backend', async () => {
    const { backend } = memoryBackend();
    const store = createSettingsStore(backend, ['ru-RU']);
    expect(store.getState()).toMatchObject({
      theme: 'system',
      language: 'ru',
      firstRunAcknowledged: false,
      loaded: false,
    });
    await store.getState().load();
    expect(store.getState()).toMatchObject({
      theme: 'system',
      language: 'ru',
      firstRunAcknowledged: false,
      loaded: true,
    });
  });

  it('loads saved values', async () => {
    const { backend } = memoryBackend({
      theme: 'dark',
      language: 'zh-CN',
      firstRunAcknowledged: true,
    });
    const store = createSettingsStore(backend, ['en-US']);
    await store.getState().load();
    expect(store.getState()).toMatchObject({
      theme: 'dark',
      language: 'zh-CN',
      firstRunAcknowledged: true,
    });
  });

  it('ignores invalid saved values', async () => {
    const { backend } = memoryBackend({
      theme: 'purple' as never,
      language: 'xx' as never,
      schematicKeys: 'emacs' as never,
    });
    const store = createSettingsStore(backend, ['en-US']);
    await store.getState().load();
    expect(store.getState()).toMatchObject({
      theme: 'system',
      language: 'en',
      schematicKeys: 'blender',
    });
  });

  it('setters update state and persist', async () => {
    const mem = memoryBackend();
    const store = createSettingsStore(mem.backend, ['en-US']);
    await store.getState().load();
    await store.getState().setTheme('dark');
    await store.getState().setLanguage('ru');
    await store.getState().acknowledgeFirstRun();
    await store.getState().setSchematicKeys('kicad');
    expect(store.getState()).toMatchObject({
      theme: 'dark',
      language: 'ru',
      firstRunAcknowledged: true,
    });
    expect(mem.saved()).toEqual({
      theme: 'dark',
      language: 'ru',
      firstRunAcknowledged: true,
      recentProjects: [],
      schematicKeys: 'kicad',
    });
  });

  it('keeps a de-duplicated list of 8 recent projects, newest first', async () => {
    const mem = memoryBackend();
    const store = createSettingsStore(mem.backend, ['en-US']);
    for (let i = 0; i < 10; i++) await store.getState().addRecent(`/p/${i}.idraft`);
    await store.getState().addRecent('/p/5.idraft');
    const recent = store.getState().recentProjects;
    expect(recent[0]).toBe('/p/5.idraft');
    expect(recent).toHaveLength(8);
    expect(new Set(recent).size).toBe(8);
    await store.getState().removeRecent('/p/5.idraft');
    expect(store.getState().recentProjects).not.toContain('/p/5.idraft');
  });
});
