import { create } from 'zustand';
import { useTranslation } from 'react-i18next';
import { Button } from '../../components/Button';
import { Dialog } from '../../components/Dialog';

export type UnsavedChoice = 'save' | 'discard' | 'cancel';

interface UnsavedState {
  name: string | null;
  resolve: ((c: UnsavedChoice) => void) | null;
}

const useUnsaved = create<UnsavedState>()(() => ({ name: null, resolve: null }));

/** Asks the person what to do with unsaved changes in project `name`. */
export function askUnsaved(name: string): Promise<UnsavedChoice> {
  return new Promise((resolve) => useUnsaved.setState({ name, resolve }));
}

export function UnsavedDialog() {
  const { t } = useTranslation();
  const { name, resolve } = useUnsaved();
  const answer = (c: UnsavedChoice) => {
    useUnsaved.setState({ name: null, resolve: null });
    resolve?.(c);
  };
  return (
    <Dialog
      open={resolve !== null}
      title={t('unsaved.title')}
      onClose={() => answer('cancel')}
      testId="unsaved-dialog"
      actions={
        <>
          <Button variant="ghost" onClick={() => answer('cancel')}>
            {t('unsaved.cancel')}
          </Button>
          <Button data-testid="unsaved-discard" onClick={() => answer('discard')}>
            {t('unsaved.discard')}
          </Button>
          <Button variant="primary" data-testid="unsaved-save" onClick={() => answer('save')}>
            {t('unsaved.save')}
          </Button>
        </>
      }
    >
      {t('unsaved.body', { name })}
    </Dialog>
  );
}
