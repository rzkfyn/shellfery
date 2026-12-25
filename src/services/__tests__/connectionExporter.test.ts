import { describe, it, expect } from 'vitest';
import { exportToFileZillaXml } from '../connectionExporter';
import type { SavedConnection } from '../../types';

function decodeBase64Utf8(b64: string): string {
  const binary = atob(b64);
  const bytes = Uint8Array.from(binary, (ch) => ch.charCodeAt(0));
  return new TextDecoder().decode(bytes);
}

describe('exportToFileZillaXml UTF-8 password encoding', () => {
  it('encodes non-Latin1 passwords (accented, CJK, emoji) as UTF-8 base64 without throwing', () => {
    const passwords = [
      'pässwörd-éàü',
      'パスワード123',
      'mypass-🔑🚀',
    ];

    for (const password of passwords) {
      const conn: SavedConnection = {
        id: '1',
        name: 'UTF8 Server',
        host: 'example.com',
        port: 22,
        username: 'admin',
        authType: 'password',
        password,
        createdAt: 0,
        updatedAt: 0,
      };

      const xml = exportToFileZillaXml([conn]);
      const match = xml.match(/<Pass encoding="base64">([^<]+)<\/Pass>/);
      expect(match).not.toBeNull();
      expect(decodeBase64Utf8(match![1])).toBe(password);
    }
  });
});
