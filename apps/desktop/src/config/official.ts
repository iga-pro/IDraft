// The only place official URLs and donation addresses live in the UI.
// Changing any of them must be a deliberate, reviewed commit: tests pin them.

export const OFFICIAL_SOURCES = [
  { label: 'iga-pro.ru/idraft', url: 'https://iga-pro.ru/idraft' },
  { label: 'github.com/iga-pro/IDraft', url: 'https://github.com/iga-pro/IDraft' },
] as const;

export const HOMEPAGE = 'https://iga-pro.ru';
export const RELEASES_URL = 'https://github.com/iga-pro/IDraft/releases';
export const LICENSE_URL = 'https://github.com/iga-pro/IDraft/blob/main/LICENSE';
export const PUBLISHER = 'IgaTheDev';

export type DonationId = 'btc' | 'eth' | 'ton';

export const DONATIONS: readonly { id: DonationId; address: string }[] = [
  { id: 'btc', address: 'bc1pyycvvpd8f4d5uehaktqlmkgfsyged7ezlj3cvvf4t32lwwttcdnqhmh8n9' },
  { id: 'eth', address: '0x0d6cE68A0E0a0F9De39Db67B909B2f99B0358Df7' },
  { id: 'ton', address: 'UQCVmgKDi8aYhZojkTXYvy93tJDVKxQOpmbFSeBmEXxmFEwH' },
];
