export interface PaletteItem {
  id: string;
  /** Translated title. */
  title: string;
  /** Translated description. */
  description: string;
}

/**
 * Filters commands by every word of `query` (case-insensitive, any script),
 * looking at title, description and id. Title-prefix matches come first;
 * otherwise the original order is kept.
 */
export function searchCommands(items: PaletteItem[], query: string): PaletteItem[] {
  const words = query.toLocaleLowerCase().split(/\s+/).filter(Boolean);
  if (words.length === 0) return items;
  const scored: { item: PaletteItem; score: number; index: number }[] = [];
  items.forEach((item, index) => {
    const title = item.title.toLocaleLowerCase();
    const hay = `${title}\n${item.description.toLocaleLowerCase()}\n${item.id.toLowerCase()}`;
    if (!words.every((w) => hay.includes(w))) return;
    const score = title.startsWith(words[0]) ? 0 : title.includes(words[0]) ? 1 : 2;
    scored.push({ item, score, index });
  });
  scored.sort((a, b) => a.score - b.score || a.index - b.index);
  return scored.map((s) => s.item);
}
