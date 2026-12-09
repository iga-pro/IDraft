// Offline checksum validation of the donation addresses, so a typo can never ship.
import { keccak_256 } from '@noble/hashes/sha3.js';

const BECH32 = 'qpzry9x8gf2tvdw0s3jn54khce6mua7l';
const BECH32M_CONST = 0x2bc830a3;

function polymod(values: number[]): number {
  const gen = [0x3b6a57b2, 0x26508e6d, 0x1ea119fa, 0x3d4233dd, 0x2a1462b3];
  let chk = 1;
  for (const v of values) {
    const top = chk >>> 25;
    chk = ((chk & 0x1ffffff) << 5) ^ v;
    for (let i = 0; i < 5; i++) if ((top >>> i) & 1) chk ^= gen[i];
  }
  return chk >>> 0;
}

/** Bitcoin taproot-style address (witness v1+, bech32m, BIP-350) on mainnet. */
export function isValidBtcBech32m(addr: string): boolean {
  if (addr !== addr.toLowerCase() || !addr.startsWith('bc1')) return false;
  const data = [...addr.slice(3)].map((c) => BECH32.indexOf(c));
  if (data.length < 7 || data.includes(-1)) return false;
  const hrp = [...'bc'].map((c) => c.charCodeAt(0));
  const expanded = [...hrp.map((c) => c >> 5), 0, ...hrp.map((c) => c & 31)];
  if (polymod([...expanded, ...data]) !== BECH32M_CONST) return false;
  return data[0] >= 1 && data[0] <= 16; // witness version 1..16 uses bech32m
}

/** Ethereum address with EIP-55 mixed-case checksum. */
export function isValidEthChecksum(addr: string): boolean {
  if (!/^0x[0-9a-fA-F]{40}$/.test(addr)) return false;
  const hex = addr.slice(2);
  const hash = keccak_256(new TextEncoder().encode(hex.toLowerCase()));
  for (let i = 0; i < 40; i++) {
    const nibble = (hash[i >> 1] >> (i % 2 === 0 ? 4 : 0)) & 0xf;
    const c = hex[i];
    if (/[a-f]/.test(c) && nibble >= 8) return false;
    if (/[A-F]/.test(c) && nibble < 8) return false;
  }
  return true;
}

function crc16xmodem(bytes: Uint8Array): number {
  let crc = 0;
  for (const b of bytes) {
    crc ^= b << 8;
    for (let i = 0; i < 8; i++)
      crc = crc & 0x8000 ? ((crc << 1) ^ 0x1021) & 0xffff : (crc << 1) & 0xffff;
  }
  return crc;
}

/** TON user-friendly address: 48 base64url chars = 36 bytes ending in CRC16-XMODEM. */
export function isValidTonFriendly(addr: string): boolean {
  if (!/^[A-Za-z0-9_-]{48}$/.test(addr)) return false;
  const bin = atob(addr.replace(/-/g, '+').replace(/_/g, '/'));
  const bytes = Uint8Array.from(bin, (c) => c.charCodeAt(0));
  if (bytes.length !== 36) return false;
  const crc = crc16xmodem(bytes.subarray(0, 34));
  return bytes[34] === crc >> 8 && bytes[35] === (crc & 0xff);
}
