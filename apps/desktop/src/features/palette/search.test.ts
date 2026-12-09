import { describe, expect, it } from 'vitest';
import { searchCommands, type PaletteItem } from './search';

const items: PaletteItem[] = [
  { id: 'project_save', title: 'Save project', description: 'Save the project to its file.' },
  { id: 'project_set_name', title: 'Rename project', description: "Change the project's name." },
  { id: 'undo', title: 'Undo', description: 'Undo the last step.' },
  { id: 'redo', title: 'Redo', description: 'Redo the last undone step.' },
];
const ids = (r: PaletteItem[]) => r.map((i) => i.id);

describe('searchCommands', () => {
  it('returns everything, in order, for an empty query', () => {
    expect(ids(searchCommands(items, '  '))).toEqual(ids(items));
  });

  it('puts title-prefix matches before other matches', () => {
    // "undo" is a prefix of "Undo" and appears inside the description of "Redo".
    expect(ids(searchCommands(items, 'undo'))).toEqual(['undo', 'redo']);
  });

  it('matches ids and descriptions, case-insensitively', () => {
    expect(ids(searchCommands(items, 'SET_NAME'))).toEqual(['project_set_name']);
    expect(ids(searchCommands(items, "project's"))).toEqual(['project_set_name']);
  });

  it('matches Cyrillic and Chinese titles', () => {
    const ru = [{ id: 'project_set_name', title: 'Переименовать проект', description: '' }];
    const zh = [{ id: 'undo', title: '撤销', description: '撤销上一步。' }];
    expect(ids(searchCommands(ru, 'ПЕРЕИМ'))).toEqual(['project_set_name']);
    expect(ids(searchCommands(zh, '撤'))).toEqual(['undo']);
  });

  it('requires every word of the query to match', () => {
    expect(ids(searchCommands(items, 'save name'))).toEqual([]);
    expect(ids(searchCommands(items, 'rename proj'))).toEqual(['project_set_name']);
  });
});
