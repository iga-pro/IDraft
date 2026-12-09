import { openUrl } from '@tauri-apps/plugin-opener';
import { ExternalLink as Icon } from 'lucide-react';
import type { ReactNode } from 'react';

/** Opens `href` in the system browser (never inside the app window). */
export function ExternalLink({
  href,
  children,
  testId,
}: {
  href: string;
  children: ReactNode;
  testId?: string;
}) {
  return (
    <a
      href={href}
      data-testid={testId}
      onClick={(e) => {
        e.preventDefault();
        void openUrl(href);
      }}
      className="inline-flex items-center gap-1 font-medium text-mask underline decoration-mask/40 underline-offset-2 hover:decoration-mask"
    >
      {children}
      <Icon size={12} />
    </a>
  );
}
