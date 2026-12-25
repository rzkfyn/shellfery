import { describe, it, expect, beforeEach, vi } from 'vitest';
import { useFileManagerStore } from '../fileManagerStore';
import { useSessionStore } from '../sessionStore';
import { tauriApi } from '../../services/tauri';

vi.mock('../../services/tauri', () => ({
  tauriApi: {
    sftpListDir: vi.fn(),
    localListDir: vi.fn(),
  },
}));

describe('Issue #40: SFTP Remote Path Preservation', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    useSessionStore.setState({ currentSessionId: null });
    useFileManagerStore.setState({
      remotePathBySession: {},
      remoteSessionId: null,
      remote: {
        currentPath: '',
        history: [],
        historyIndex: -1,
        entries: [],
        total: 0,
        offset: 0,
        hasMore: false,
        isLoading: false,
        error: null,
        selectedPaths: [],
      },
    });
  });

  it('records remote directory path per session on loadRemoteDir', async () => {
    vi.mocked(tauriApi.sftpListDir).mockResolvedValueOnce({
      path: '/var/log/nginx',
      entries: [],
      total: 0,
      offset: 0,
      limit: 100,
      hasMore: false,
    });

    await useFileManagerStore.getState().loadRemoteDir('session-1', '/var/log/nginx');

    const state = useFileManagerStore.getState();
    expect(state.remote.currentPath).toBe('/var/log/nginx');
    expect(state.remotePathBySession['session-1']).toBe('/var/log/nginx');
  });

  it('preserves distinct paths across multiple sessions', async () => {
    vi.mocked(tauriApi.sftpListDir)
      .mockResolvedValueOnce({
        path: '/etc/nginx',
        entries: [],
        total: 0,
        offset: 0,
        limit: 100,
        hasMore: false,
      })
      .mockResolvedValueOnce({
        path: '/home/ubuntu/app',
        entries: [],
        total: 0,
        offset: 0,
        limit: 100,
        hasMore: false,
      });

    await useFileManagerStore.getState().loadRemoteDir('session-1', '/etc/nginx');
    await useFileManagerStore.getState().loadRemoteDir('session-2', '/home/ubuntu/app');

    const state = useFileManagerStore.getState();
    expect(state.remotePathBySession['session-1']).toBe('/etc/nginx');
    expect(state.remotePathBySession['session-2']).toBe('/home/ubuntu/app');
  });

  it('clears remote path when clearSessionRemotePath is called', async () => {
    useFileManagerStore.setState({
      remotePathBySession: {
        'session-1': '/var/log',
        'session-2': '/etc',
      },
    });

    useFileManagerStore.getState().clearSessionRemotePath('session-1');

    const state = useFileManagerStore.getState();
    expect(state.remotePathBySession['session-1']).toBeUndefined();
    expect(state.remotePathBySession['session-2']).toBe('/etc');
  });

  describe('one pane shared by several sessions', () => {
    const listing = (path: string, name: string) => ({
      path,
      entries: [{ name, path: `${path}/${name}`, size: 1, isDir: false, isSymlink: false }],
      total: 1,
      offset: 0,
      limit: 100,
      hasMore: false,
    });
    const load = (id: string, path: string) => useFileManagerStore.getState().loadRemoteDir(id, path);
    const names = () => useFileManagerStore.getState().remote.entries.map((e) => e.name);

    it('ignores a late listing or error from the session that was left', async () => {
      for (const settle of ['resolve', 'reject'] as const) {
        let finishOld = () => {};
        vi.mocked(tauriApi.sftpListDir).mockImplementationOnce(
          () =>
            new Promise((resolve, reject) => {
              finishOld = () =>
                settle === 'resolve' ? resolve(listing('/root', 'a.txt')) : reject(new Error('timed out'));
            })
        );
        useSessionStore.setState({ currentSessionId: 'a' });
        const old = load('a', '/root');

        useSessionStore.setState({ currentSessionId: 'b' });
        vi.mocked(tauriApi.sftpListDir).mockResolvedValueOnce(listing('/root', 'b.txt'));
        await load('b', '/root');
        finishOld();
        await old;

        expect(names()).toEqual(['b.txt']);
        expect(useFileManagerStore.getState().remote.error).toBeNull();
      }
    });

    it('does not load a background session into the visible pane', async () => {
      useSessionStore.setState({ currentSessionId: 'b' });
      vi.mocked(tauriApi.sftpListDir).mockResolvedValueOnce(listing('/root', 'b.txt'));
      await load('b', '/root');
      await load('a', '/root');
      expect(tauriApi.sftpListDir).toHaveBeenCalledTimes(1);
      expect(names()).toEqual(['b.txt']);
    });

    it('drops the previous host files even when the new listing fails', async () => {
      vi.mocked(tauriApi.sftpListDir).mockResolvedValueOnce(listing('/root', 'a.txt'));
      await load('a', '/root');
      vi.mocked(tauriApi.sftpListDir).mockRejectedValueOnce(new Error('denied'));
      await load('b', '/root');
      expect(names()).toEqual([]);
      expect(useFileManagerStore.getState().remote.error).toBe('denied');
    });
  });
});
