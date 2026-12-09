import { describe, expect, it } from 'vitest';
import { DONATIONS, OFFICIAL_SOURCES } from '../../config/official';
import { isValidBtcBech32m, isValidEthChecksum, isValidTonFriendly } from './addresses';

const address = (id: string) => DONATIONS.find((d) => d.id === id)!.address;

/** Replaces the character at `i` with another one from the same alphabet. */
function mutate(s: string, i: number, alphabet: string): string {
  const next = alphabet[(alphabet.indexOf(s[i]) + 1) % alphabet.length];
  return s.slice(0, i) + next + s.slice(i + 1);
}

describe('donation addresses', () => {
  it('are exactly the owner-provided ones', () => {
    expect(DONATIONS).toEqual([
      { id: 'btc', address: 'bc1pyycvvpd8f4d5uehaktqlmkgfsyged7ezlj3cvvf4t32lwwttcdnqhmh8n9' },
      { id: 'eth', address: '0x0d6cE68A0E0a0F9De39Db67B909B2f99B0358Df7' },
      { id: 'ton', address: 'UQCVmgKDi8aYhZojkTXYvy93tJDVKxQOpmbFSeBmEXxmFEwH' },
    ]);
  });

  it('BTC passes bech32m and a one-character typo fails', () => {
    const a = address('btc');
    expect(isValidBtcBech32m(a)).toBe(true);
    const charset = 'qpzry9x8gf2tvdw0s3jn54khce6mua7l';
    for (const i of [5, 20, a.length - 1])
      expect(isValidBtcBech32m(mutate(a, i, charset))).toBe(false);
    expect(isValidBtcBech32m('bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t4')).toBe(false); // bech32, not m
  });

  it('ETH passes EIP-55 and a flipped letter case fails', () => {
    const a = address('eth');
    expect(isValidEthChecksum(a)).toBe(true);
    const i = a.indexOf('E');
    expect(isValidEthChecksum(a.slice(0, i) + 'e' + a.slice(i + 1))).toBe(false);
    expect(isValidEthChecksum(a.toLowerCase().replace('0x0d6', '0x0D6'))).toBe(false);
  });

  it('TON passes CRC16 and a one-character typo fails', () => {
    const a = address('ton');
    expect(isValidTonFriendly(a)).toBe(true);
    const b64url = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_';
    for (const i of [3, 25, 40]) expect(isValidTonFriendly(mutate(a, i, b64url))).toBe(false);
    expect(isValidTonFriendly(a.slice(1))).toBe(false);
  });
});

describe('official sources', () => {
  it('are exactly the two spec URLs', () => {
    expect(OFFICIAL_SOURCES.map((s) => s.url)).toEqual([
      'https://iga-pro.ru/idraft',
      'https://github.com/iga-pro/IDraft',
    ]);
  });
});
