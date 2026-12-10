import {
  CircleDot,
  Cpu,
  Flag,
  Minus,
  MousePointer2,
  Slash,
  SquareDashed,
  Tag,
  Tags,
  Type,
  Workflow,
  X,
  Zap,
  type LucideIcon,
} from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { KEYMAPS, type Action, type Preset } from './keymaps';
import type { Tool } from './tools/controller';

const TOOLS: { action: Action; label: string; icon: LucideIcon }[] = [
  { action: 'add_symbol', label: 'add_symbol', icon: Cpu },
  { action: 'wire', label: 'wire', icon: Minus },
  { action: 'bus', label: 'bus', icon: Workflow },
  { action: 'bus_entry', label: 'bus_entry', icon: Slash },
  { action: 'label', label: 'label_tool', icon: Tag },
  { action: 'global_label', label: 'global_label', icon: Tags },
  { action: 'hier_label', label: 'hier_label', icon: Flag },
  { action: 'power', label: 'power', icon: Zap },
  { action: 'junction', label: 'junction', icon: CircleDot },
  { action: 'no_connect', label: 'no_connect', icon: X },
  { action: 'text', label: 'text', icon: Type },
  { action: 'sheet', label: 'sheet', icon: SquareDashed },
];

/** The key an action has in a preset, as the presets spell it. */
function keyFor(preset: Preset, action: Action): string | null {
  return Object.entries(KEYMAPS[preset]).find(([, a]) => a === action)?.[0] ?? null;
}

/** The schematic tools, each with its key in the current key set. */
export function Toolbar({
  tool,
  preset,
  onAction,
  onSelect,
}: {
  tool: Tool;
  preset: Preset;
  onAction(a: Action): void;
  onSelect(): void;
}) {
  const { t } = useTranslation();
  const button = (
    key: string,
    label: string,
    Icon: LucideIcon,
    pressed: boolean,
    hint: string | null,
    onClick: () => void,
  ) => (
    <button
      key={key}
      type="button"
      aria-label={label}
      aria-pressed={pressed}
      title={hint ? `${label} (${hint})` : label}
      onClick={onClick}
      className={`flex h-8 w-8 items-center justify-center rounded-md ${
        pressed ? 'bg-mask text-mask-ink' : 'text-ink-soft hover:bg-raised hover:text-ink'
      }`}
    >
      <Icon size={16} />
    </button>
  );
  return (
    <nav
      aria-label={t('schematic.tools.label')}
      data-testid="schematic-toolbar"
      className="flex shrink-0 flex-col gap-1 border-r border-line bg-surface p-1"
    >
      {button(
        'select',
        t('schematic.tools.select'),
        MousePointer2,
        tool === 'select',
        'Esc',
        onSelect,
      )}
      {TOOLS.map(({ action, label, icon }) =>
        button(
          action,
          t(`schematic.tools.${label}`),
          icon,
          tool === action,
          keyFor(preset, action),
          () => onAction(action),
        ),
      )}
    </nav>
  );
}
