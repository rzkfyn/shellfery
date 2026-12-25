import { describe, it, expect, vi, beforeEach } from 'vitest';
import type { TransferProgress } from '../../types';

const listeners = new Map<string, (p: TransferProgress) => void>();
const unlisten = vi.fn();

vi.mock('../../services/tauri', () => ({
  tauriApi: {
    onTransferProgress: vi.fn(async (id: string, cb: (p: TransferProgress) => void) => {
      listeners.set(id, cb);
      return unlisten;
    }),
    sftpUpload: vi.fn(),
    sftpDownload: vi.fn(),
    sftpCancelTransfer: vi.fn(),
    sftpListDir: vi.fn(),
    localListDir: vi.fn(),
  },
}));

import { tauriApi } from '../../services/tauri';
import { useTransferStore, isFinished } from '../transferStore';
import { useSessionStore } from '../sessionStore';
import { useFileManagerStore } from '../fileManagerStore';

const upload = vi.mocked(tauriApi.sftpUpload);
const cancel = vi.mocked(tauriApi.sftpCancelTransfer);
const listDir = vi.mocked(tauriApi.sftpListDir);

const items = ['a', 'b', 'c'].map((n) => ({ src: `/l/${n}`, dest: `/r/${n}`, size: 10 }));
const statuses = () => Object.values(useTransferStore.getState().transfers).map((t) => t.status);
const tick = () => new Promise((r) => setTimeout(r, 0));
const emit = (id: string, status: TransferProgress['status'], error?: string) =>
  // Terminal events from the backend carry no byte counts.
  listeners.get(id)!({ transferId: id, fileName: '/full/path', bytesTransferred: 0, totalBytes: 0, percentage: 0, status, error });
const startedId = (call: number) => upload.mock.calls[call][3];

beforeEach(() => {
  vi.clearAllMocks();
  listeners.clear();
  upload.mockResolvedValue(undefined);
  cancel.mockResolvedValue(undefined);
  listDir.mockResolvedValue({ path: '/r', entries: [], total: 0, offset: 0, limit: 100, hasMore: false });
  useTransferStore.setState({ transfers: {} });
  useSessionStore.setState({
    currentSessionId: 's1',
    activeSessions: [{ id: 's1', status: 'connected' } as never],
  });
  useFileManagerStore.setState((s) => ({ remote: { ...s.remote, currentPath: '/r' } }));
});

describe('transfer queue', () => {
  it('runs one at a time and refreshes the destination once', async () => {
    const batch = useTransferStore.getState().enqueueBatch('s1', true, items);
    for (let i = 0; i < 3; i++) {
      await tick();
      expect(upload).toHaveBeenCalledTimes(i + 1);
      emit(startedId(i), 'completed');
    }
    expect(await batch).toEqual({ failed: [] });
    expect(statuses()).toEqual(['completed', 'completed', 'completed']);
    expect(Object.values(useTransferStore.getState().transfers)[0]).toMatchObject({ fileName: 'a', bytesTransferred: 10 });
    expect(listDir).toHaveBeenCalledTimes(1);
    expect(unlisten).toHaveBeenCalledTimes(3);
  });

  it('keeps going after a failed file', async () => {
    const batch = useTransferStore.getState().enqueueBatch('s1', true, items);
    await tick();
    emit(startedId(0), 'failed', 'disk full');
    await tick();
    emit(startedId(1), 'completed');
    await tick();
    emit(startedId(2), 'completed');
    expect((await batch).failed).toEqual([{ name: 'a', error: 'disk full' }]);
    expect(statuses()).toEqual(['failed', 'completed', 'completed']);
  });

  it('does not hang when the start call rejects', async () => {
    upload.mockRejectedValueOnce(new Error('no session'));
    const batch = useTransferStore.getState().enqueueBatch('s1', true, items.slice(0, 2));
    await tick();
    emit(startedId(1), 'completed');
    expect((await batch).failed).toEqual([{ name: 'a', error: 'no session' }]);
    expect(unlisten).toHaveBeenCalledTimes(2);
  });

  it('fails the remaining files when the session disconnects', async () => {
    const batch = useTransferStore.getState().enqueueBatch('s1', true, items);
    await tick();
    useSessionStore.setState({ activeSessions: [] });
    expect((await batch).failed).toHaveLength(3);
    expect(upload).toHaveBeenCalledTimes(1);
    expect(listDir).not.toHaveBeenCalled();
    expect(unlisten).toHaveBeenCalledTimes(3);
  });

  it('cancel all stops the running file and never starts the rest', async () => {
    const batch = useTransferStore.getState().enqueueBatch('s1', true, items);
    await tick();
    useTransferStore.getState().cancelAll();
    expect(cancel).toHaveBeenCalledWith(startedId(0));
    // A cancelled directory reports only "failed".
    emit(startedId(0), 'failed', 'Transfer cancelled by user');
    expect(await batch).toEqual({ failed: [] });
    expect(upload).toHaveBeenCalledTimes(1);
    expect(statuses()).toEqual(['cancelled', 'cancelled', 'cancelled']);
    expect(statuses().every(isFinished)).toBe(true);
  });

  it('cancels a single queued file without calling the backend', async () => {
    const batch = useTransferStore.getState().enqueueBatch('s1', true, items);
    await tick();
    const second = Object.keys(useTransferStore.getState().transfers)[1];
    await useTransferStore.getState().cancelTransfer(second);
    expect(cancel).not.toHaveBeenCalled();
    emit(startedId(0), 'completed');
    await tick();
    emit(startedId(1), 'completed');
    await batch;
    expect(upload.mock.calls.map((c) => c[1])).toEqual(['/l/a', '/l/c']);
    expect(statuses()).toEqual(['completed', 'cancelled', 'completed']);
  });
});
