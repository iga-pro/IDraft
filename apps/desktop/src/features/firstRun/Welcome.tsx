import { useState } from 'react';
import { DonateDialog } from '../donate/DonateDialog';
import { FirstRunDialog } from './FirstRunDialog';

/** How long the donation request after the first-run notice stays open. */
export const FIRST_RUN_DONATE_DELAY_MS = 2000;

/**
 * The official-sources notice (first launch, or from Help) and, once after
 * the first launch's notice, the donation request.
 */
export function Welcome({
  acknowledged,
  sourcesOpen,
  onAcknowledge,
}: {
  acknowledged: boolean;
  sourcesOpen: boolean;
  onAcknowledge(): void;
}) {
  const [askDonation, setAskDonation] = useState(false);
  return (
    <>
      <FirstRunDialog
        open={!acknowledged || sourcesOpen}
        onAcknowledge={() => {
          if (!acknowledged) setAskDonation(true);
          onAcknowledge();
        }}
      />
      {askDonation && (
        <DonateDialog
          open
          closeDelayMs={FIRST_RUN_DONATE_DELAY_MS}
          onClose={() => setAskDonation(false)}
        />
      )}
    </>
  );
}
