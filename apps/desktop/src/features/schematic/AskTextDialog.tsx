import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Button } from '../../components/Button';
import { Dialog } from '../../components/Dialog';

/**
 * Asks for the text a tool needs (a label, a power net, a sheet name) before
 * it starts. Give it a new `key` per question: it starts from `initial`.
 */
export function AskTextDialog({
  open,
  title,
  initial,
  onSubmit,
  onClose,
}: {
  open: boolean;
  title: string;
  initial: string;
  onSubmit(text: string): void;
  onClose(): void;
}) {
  const { t } = useTranslation();
  const [text, setText] = useState(initial);
  const ok = text.trim().length > 0;
  const submit = () => ok && onSubmit(text.trim());
  return (
    <Dialog
      open={open}
      title={title}
      onClose={onClose}
      testId="ask-text"
      actions={
        <>
          <Button onClick={onClose}>{t('schematic.ask.cancel')}</Button>
          <Button variant="primary" disabled={!ok} onClick={submit}>
            {t('schematic.ask.ok')}
          </Button>
        </>
      }
    >
      <input
        autoFocus
        aria-label={title}
        value={text}
        onChange={(e) => setText(e.target.value)}
        onKeyDown={(e) => e.key === 'Enter' && submit()}
        className="w-full rounded-md border border-line bg-raised px-3 py-2 text-[13px] text-ink outline-none focus:border-mask"
      />
    </Dialog>
  );
}
