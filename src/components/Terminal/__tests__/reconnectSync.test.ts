import { describe, it, expect } from 'vitest';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { shouldSyncResizeAfterReconnect } from '../useTerminalSession';

describe('Terminal reconnect resize & single ssh:closed owner', () => {
  it('syncs PTY resize only when transitioning from reconnecting to connected', () => {
    expect(shouldSyncResizeAfterReconnect('reconnecting', 'connected')).toBe(true);
    expect(shouldSyncResizeAfterReconnect('connected', 'connected')).toBe(false);
    expect(shouldSyncResizeAfterReconnect('disconnected', 'reconnecting')).toBe(false);
    expect(shouldSyncResizeAfterReconnect('connecting', 'connected')).toBe(false);
    expect(shouldSyncResizeAfterReconnect(undefined, 'connected')).toBe(false);
    expect(shouldSyncResizeAfterReconnect('reconnecting', 'disconnected')).toBe(false);
  });

  it('does not register a competing ssh:closed listener or call markSessionClosed in useTerminalSession', () => {
    const source = readFileSync(
      resolve(__dirname, '../useTerminalSession.ts'),
      'utf-8'
    );
    expect(source).not.toContain('onSshClosed(');
    expect(source).not.toContain('markSessionClosed(');
  });
});
