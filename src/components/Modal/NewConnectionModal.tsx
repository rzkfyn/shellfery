import React, { useState, useEffect, useId } from 'react';
import { SessionConfig, AuthType, SavedConnection, ConnectionBookmark, QuickCommand } from '../../types';
import { X, Key, Lock, ArrowRight, Save, FolderOpen, Bookmark, Plus, Trash2, Zap } from 'lucide-react';
import { open } from '@tauri-apps/plugin-dialog';
import { Dialog } from '../Common/Dialog';
import { btnGhostCls, btnPrimaryCls, btnSecondaryCls, iconBtnCls, inputCls, focusRingCls } from '../Common/ui';

export type ModalMode = 'new' | 'edit';

interface NewConnectionModalProps {
  isOpen: boolean;
  mode: ModalMode;
  editingConnection?: SavedConnection | null;
  onClose: () => void;
  onSave: (conn: SavedConnection) => Promise<void>;
  onSaveAndConnect: (conn: SavedConnection, config: SessionConfig) => Promise<void>;
  isLoading: boolean;
  error: string | null;
}

export const NewConnectionModal: React.FC<NewConnectionModalProps> = ({
  isOpen,
  mode,
  editingConnection,
  onClose,
  onSave,
  onSaveAndConnect,
  isLoading,
  error,
}) => {
  const [name, setName] = useState('');
  const [host, setHost] = useState('');
  const [port, setPort] = useState(22);
  const [username, setUsername] = useState('root');
  const [authType, setAuthType] = useState<AuthType>('password');
  const [password, setPassword] = useState('');
  const [privateKeyPath, setPrivateKeyPath] = useState('');
  const [passphrase, setPassphrase] = useState('');
  const [savePassword, setSavePassword] = useState(true);
  const [folder, setFolder] = useState('');
  const [bookmarks, setBookmarks] = useState<ConnectionBookmark[]>([]);
  const [showBookmarks, setShowBookmarks] = useState(false);
  const [quickCommands, setQuickCommands] = useState<QuickCommand[]>([]);
  const [showQuickCommands, setShowQuickCommands] = useState(false);

  const idPrefix = useId();
  const titleId = `${idPrefix}-title`;

  useEffect(() => {
    if (!isOpen) return;
    if (mode === 'edit' && editingConnection) {
      setName(editingConnection.name);
      setHost(editingConnection.host);
      setPort(editingConnection.port);
      setUsername(editingConnection.username);
      setAuthType(editingConnection.authType);
      setPrivateKeyPath(editingConnection.privateKeyPath || '');
      setPassword(editingConnection.password || '');
      setPassphrase(editingConnection.passphrase || '');
      setSavePassword(Boolean(editingConnection.password || editingConnection.passphrase));
      setFolder(editingConnection.folder || '');
      setBookmarks(editingConnection.bookmarks || []);
      setShowBookmarks(Boolean(editingConnection.bookmarks && editingConnection.bookmarks.length > 0));
      setQuickCommands(editingConnection.quickCommands || []);
      setShowQuickCommands(Boolean(editingConnection.quickCommands && editingConnection.quickCommands.length > 0));
    } else {
      setName('');
      setHost('');
      setPort(22);
      setUsername('root');
      setAuthType('password');
      setPassword('');
      setPrivateKeyPath('');
      setPassphrase('');
      setSavePassword(true);
      setFolder('');
      setBookmarks([]);
      setShowBookmarks(false);
      setQuickCommands([]);
      setShowQuickCommands(false);
    }
  }, [isOpen, mode, editingConnection]);

  if (!isOpen) return null;

  const connId = (mode === 'edit' && editingConnection?.id) || crypto.randomUUID();

  const buildSavedConnection = (): SavedConnection => ({
    id: connId,
    name: name || host,
    host,
    port: Number(port) || 22,
    username,
    authType,
    privateKeyPath: authType === 'key' ? privateKeyPath : undefined,
    password: authType === 'password' && savePassword && password ? password : undefined,
    passphrase: authType === 'key' && savePassword && passphrase ? passphrase : undefined,
    folder: folder.trim() || undefined,
    bookmarks: bookmarks.length > 0 ? bookmarks : undefined,
    quickCommands: quickCommands.length > 0 ? quickCommands : undefined,
    originalKeyCodes: editingConnection?.originalKeyCodes,
    createdAt: editingConnection?.createdAt || 0,
    updatedAt: 0,
  });

  const buildSessionConfig = (): SessionConfig => ({
    name: name || host,
    host,
    port: Number(port) || 22,
    username,
    authType,
    password: authType === 'password' ? password : undefined,
    privateKeyPath: authType === 'key' ? privateKeyPath : undefined,
    passphrase: authType === 'key' && passphrase ? passphrase : undefined,
    bookmarks: bookmarks.length > 0 ? bookmarks : undefined,
    quickCommands: quickCommands.length > 0 ? quickCommands : undefined,
  });

  const handleSaveOnly = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!host || !username) return;
    await onSave(buildSavedConnection());
  };

  const handleSaveAndConnect = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!host || !username) return;
    await onSaveAndConnect(buildSavedConnection(), buildSessionConfig());
  };

  return (
    <Dialog
      isOpen={isOpen}
      onClose={onClose}
      ariaLabelledBy={titleId}
      maxWidthClass="max-w-3xl"
      className="bg-surface flex flex-col max-h-[min(85vh,calc(100vh-2rem))] select-none"
    >
      {/* Header */}
      <div className="flex items-center justify-between border-b border-line bg-app px-4 py-3 shrink-0">
        <h3 id={titleId} className="text-xs font-semibold text-slate-100">
          {mode === 'edit' ? 'Edit Connection Profile' : 'New Connection Profile'}
        </h3>
        <button
          type="button"
          onClick={onClose}
          aria-label="Close"
          title="Close"
          className={iconBtnCls}
        >
          <X className="h-3.5 w-3.5" />
        </button>
      </div>

      {/* Form */}
      <form onSubmit={handleSaveAndConnect} className="flex flex-col flex-1 min-h-0 overflow-hidden">
        <div className="p-4 space-y-4 flex-1 min-h-0 overflow-y-auto">
          {error && (
            <div
              role="alert"
              className="p-2.5 rounded-md bg-rose-950/40 border border-rose-800 text-rose-300 text-xs"
            >
              {error}
            </div>
          )}

          <div className="grid grid-cols-1 md:grid-cols-2 gap-5 items-start">
            {/* Left Column: General & Credentials */}
            <div className="space-y-3.5">
              <div>
                <label htmlFor={`${idPrefix}-name`} className="block mb-1 text-xs font-medium text-slate-300">
                  Profile Name
                </label>
                <input
                  id={`${idPrefix}-name`}
                  type="text"
                  autoFocus
                  value={name}
                  onChange={(e) => setName(e.target.value)}
                  placeholder="e.g. Production Server"
                  className={inputCls}
                />
              </div>

              <div>
                <label htmlFor={`${idPrefix}-folder`} className="block mb-1 text-xs font-medium text-slate-300">
                  Folder / Group (Optional)
                </label>
                <input
                  id={`${idPrefix}-folder`}
                  type="text"
                  value={folder}
                  onChange={(e) => setFolder(e.target.value)}
                  placeholder="e.g. Production or Work/API"
                  className={inputCls}
                />
              </div>

              <div className="grid grid-cols-3 gap-2">
                <div className="col-span-2">
                  <label htmlFor={`${idPrefix}-host`} className="block mb-1 text-xs font-medium text-slate-300">
                    Host / IP Target *
                  </label>
                  <input
                    id={`${idPrefix}-host`}
                    type="text"
                    required
                    value={host}
                    onChange={(e) => setHost(e.target.value)}
                    placeholder="10.0.0.1"
                    className={inputCls}
                  />
                </div>
                <div>
                  <label htmlFor={`${idPrefix}-port`} className="block mb-1 text-xs font-medium text-slate-300">
                    Port
                  </label>
                  <input
                    id={`${idPrefix}-port`}
                    type="number"
                    value={port}
                    onChange={(e) => setPort(Number(e.target.value))}
                    className={inputCls}
                  />
                </div>
              </div>

              <div>
                <label htmlFor={`${idPrefix}-user`} className="block mb-1 text-xs font-medium text-slate-300">
                  Username *
                </label>
                <input
                  id={`${idPrefix}-user`}
                  type="text"
                  required
                  value={username}
                  onChange={(e) => setUsername(e.target.value)}
                  className={inputCls}
                />
              </div>

              {/* Auth toggle */}
              <div>
                <div className="mb-1 text-xs font-medium text-slate-300">
                  Authentication Method
                </div>
                <div className="flex rounded-md bg-app p-0.5 border border-line">
                  <button
                    type="button"
                    onClick={() => setAuthType('password')}
                    className={`flex-1 py-1 rounded flex items-center justify-center gap-1.5 text-xs font-medium cursor-pointer transition-colors ${focusRingCls} ${
                      authType === 'password'
                        ? 'bg-indigo-600 text-white shadow-xs'
                        : 'text-slate-300 hover:text-white'
                    }`}
                  >
                    <Lock className="h-3 w-3" />
                    <span>Password</span>
                  </button>
                  <button
                    type="button"
                    onClick={() => setAuthType('key')}
                    className={`flex-1 py-1 rounded flex items-center justify-center gap-1.5 text-xs font-medium cursor-pointer transition-colors ${focusRingCls} ${
                      authType === 'key'
                        ? 'bg-indigo-600 text-white shadow-xs'
                        : 'text-slate-300 hover:text-white'
                    }`}
                  >
                    <Key className="h-3 w-3" />
                    <span>Private Key</span>
                  </button>
                </div>
              </div>

              {authType === 'password' ? (
                <div>
                  <label htmlFor={`${idPrefix}-password`} className="block mb-1 text-xs font-medium text-slate-300">
                    Password
                  </label>
                  <input
                    id={`${idPrefix}-password`}
                    type="password"
                    value={password}
                    onChange={(e) => setPassword(e.target.value)}
                    placeholder="Not stored on device"
                    className={inputCls}
                  />
                </div>
              ) : (
                <div className="space-y-2.5">
                  <div>
                    <label htmlFor={`${idPrefix}-keypath`} className="block mb-1 text-xs font-medium text-slate-300">
                      Key Path
                    </label>
                    <div className="flex gap-1.5">
                      <input
                        id={`${idPrefix}-keypath`}
                        type="text"
                        value={privateKeyPath}
                        onChange={(e) => setPrivateKeyPath(e.target.value)}
                        placeholder="~/.ssh/id_ed25519"
                        className={`flex-1 min-w-0 ${inputCls}`}
                      />
                      <button
                        type="button"
                        aria-label="Browse for private key file"
                        title="Browse Files"
                        onClick={async () => {
                          const selected = await open({
                            multiple: false,
                            directory: false,
                            title: 'Select Private Key',
                            filters: [
                              {
                                name: 'SSH Keys (*.ppk, *.pem, id_*, *)',
                                extensions: ['ppk', 'pem', 'key', '*'],
                              },
                            ],
                          });
                          if (selected) setPrivateKeyPath(selected);
                        }}
                        className={`flex items-center justify-center rounded-md bg-app hover:bg-surface-hover border border-line px-2.5 text-slate-300 hover:text-white cursor-pointer transition-colors ${focusRingCls}`}
                      >
                        <FolderOpen className="h-3.5 w-3.5" />
                      </button>
                    </div>
                  </div>
                  <div>
                    <label htmlFor={`${idPrefix}-passphrase`} className="block mb-1 text-xs font-medium text-slate-300">
                      Passphrase (Optional)
                    </label>
                    <input
                      id={`${idPrefix}-passphrase`}
                      type="password"
                      value={passphrase}
                      onChange={(e) => setPassphrase(e.target.value)}
                      placeholder="Not stored on device"
                      className={inputCls}
                    />
                  </div>
                </div>
              )}

              <div className="pt-1">
                <label className="flex items-center gap-2 text-xs text-slate-300 cursor-pointer select-none">
                  <input
                    type="checkbox"
                    checked={savePassword}
                    onChange={(e) => setSavePassword(e.target.checked)}
                    className="rounded accent-indigo-500 cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-indigo-500"
                  />
                  <span>Remember password/passphrase in profile</span>
                </label>
              </div>
            </div>

            {/* Right Column: SFTP Bookmarks & Quick Commands */}
            <div className="space-y-4">
              {/* SFTP Bookmarks */}
              <div className="rounded-lg bg-surface-subtle border border-line p-3 space-y-2.5">
                <div className="flex items-center justify-between gap-2">
                  <button
                    type="button"
                    onClick={() => setShowBookmarks(!showBookmarks)}
                    className={`flex items-center gap-1.5 text-xs font-medium text-slate-200 hover:text-white cursor-pointer rounded ${focusRingCls}`}
                  >
                    <Bookmark className="h-3.5 w-3.5 text-amber-400" />
                    <span>SFTP Bookmarks ({bookmarks.length})</span>
                  </button>
                  <button
                    type="button"
                    onClick={() => {
                      setShowBookmarks(true);
                      setBookmarks([
                        ...bookmarks,
                        {
                          id: typeof crypto !== 'undefined' && crypto.randomUUID ? crypto.randomUUID() : Math.random().toString(36).slice(2),
                          name: `Bookmark ${bookmarks.length + 1}`,
                          localPath: '',
                          remotePath: '',
                        },
                      ]);
                    }}
                    className={`text-xs text-indigo-300 hover:text-indigo-200 flex items-center gap-1 cursor-pointer rounded ${focusRingCls}`}
                  >
                    <Plus className="h-3 w-3" />
                    <span>Add</span>
                  </button>
                </div>

                {showBookmarks && bookmarks.length > 0 && (
                  <div className="space-y-2 max-h-40 overflow-y-auto pr-1">
                    {bookmarks.map((bm, idx) => (
                      <div key={bm.id} className="p-2 rounded bg-app border border-line space-y-1.5 text-xs">
                        <div className="flex items-center justify-between gap-2">
                          <input
                            type="text"
                            aria-label={`Bookmark ${idx + 1} name`}
                            placeholder="Bookmark Name (e.g. Web Root)"
                            value={bm.name}
                            onChange={(e) => {
                              const updated = [...bookmarks];
                              updated[idx] = { ...bm, name: e.target.value };
                              setBookmarks(updated);
                            }}
                            className="flex-1 min-w-0 bg-surface border border-line rounded px-2 py-1 text-xs text-white focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-indigo-500/60"
                          />
                          <button
                            type="button"
                            aria-label={`Remove bookmark ${bm.name}`}
                            onClick={() => setBookmarks(bookmarks.filter((_, i) => i !== idx))}
                            className={`text-slate-400 hover:text-rose-400 p-1 cursor-pointer rounded ${focusRingCls}`}
                          >
                            <Trash2 className="h-3.5 w-3.5" />
                          </button>
                        </div>
                        <div className="grid grid-cols-2 gap-2">
                          <input
                            type="text"
                            aria-label={`Bookmark ${idx + 1} local directory`}
                            placeholder="Local Dir (Optional)"
                            value={bm.localPath || ''}
                            onChange={(e) => {
                              const updated = [...bookmarks];
                              updated[idx] = { ...bm, localPath: e.target.value };
                              setBookmarks(updated);
                            }}
                            className="bg-surface border border-line rounded px-2 py-1 text-xs text-slate-200 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-indigo-500/60"
                          />
                          <input
                            type="text"
                            aria-label={`Bookmark ${idx + 1} remote directory`}
                            placeholder="Remote Dir (/var/www)"
                            value={bm.remotePath || ''}
                            onChange={(e) => {
                              const updated = [...bookmarks];
                              updated[idx] = { ...bm, remotePath: e.target.value };
                              setBookmarks(updated);
                            }}
                            className="bg-surface border border-line rounded px-2 py-1 text-xs text-slate-200 font-mono focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-indigo-500/60"
                          />
                        </div>
                      </div>
                    ))}
                  </div>
                )}
              </div>

              {/* Quick Commands */}
              <div className="rounded-lg bg-surface-subtle border border-line p-3 space-y-2.5">
                <div className="flex items-center justify-between gap-2">
                  <button
                    type="button"
                    onClick={() => setShowQuickCommands(!showQuickCommands)}
                    className={`flex items-center gap-1.5 text-xs font-medium text-slate-200 hover:text-white cursor-pointer rounded ${focusRingCls}`}
                  >
                    <Zap className="h-3.5 w-3.5 text-amber-400" />
                    <span>Quick Commands ({quickCommands.length})</span>
                  </button>
                  <button
                    type="button"
                    onClick={() => {
                      setShowQuickCommands(true);
                      setQuickCommands([
                        ...quickCommands,
                        {
                          id: typeof crypto !== 'undefined' && crypto.randomUUID ? crypto.randomUUID() : Math.random().toString(36).slice(2),
                          label: `Command ${quickCommands.length + 1}`,
                          command: '',
                        },
                      ]);
                    }}
                    className={`text-xs text-amber-400 hover:text-amber-300 flex items-center gap-1 cursor-pointer rounded ${focusRingCls}`}
                  >
                    <Plus className="h-3 w-3" />
                    <span>Add</span>
                  </button>
                </div>

                {showQuickCommands && quickCommands.length > 0 && (
                  <div className="space-y-2 max-h-40 overflow-y-auto pr-1">
                    {quickCommands.map((qc, idx) => (
                      <div key={qc.id} className="p-2 rounded bg-app border border-line space-y-1.5 text-xs">
                        <div className="flex items-center justify-between gap-2">
                          <input
                            type="text"
                            aria-label={`Quick command ${idx + 1} label`}
                            placeholder="Label (e.g. Docker Status)"
                            value={qc.label}
                            onChange={(e) => {
                              const updated = [...quickCommands];
                              updated[idx] = { ...qc, label: e.target.value };
                              setQuickCommands(updated);
                            }}
                            className="flex-1 min-w-0 bg-surface border border-line rounded px-2 py-1 text-xs text-white focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-indigo-500/60"
                          />
                          <button
                            type="button"
                            aria-label={`Remove command ${qc.label}`}
                            onClick={() => setQuickCommands(quickCommands.filter((_, i) => i !== idx))}
                            className={`text-slate-400 hover:text-rose-400 p-1 cursor-pointer rounded ${focusRingCls}`}
                          >
                            <Trash2 className="h-3.5 w-3.5" />
                          </button>
                        </div>
                        <input
                          type="text"
                          aria-label={`Quick command ${idx + 1} shell command`}
                          placeholder="Command (e.g. docker compose ps)"
                          value={qc.command}
                          onChange={(e) => {
                            const updated = [...quickCommands];
                            updated[idx] = { ...qc, command: e.target.value };
                            setQuickCommands(updated);
                          }}
                          className="w-full bg-surface border border-line rounded px-2 py-1 text-xs text-amber-300 font-mono focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-indigo-500/60"
                        />
                      </div>
                    ))}
                  </div>
                )}
              </div>
            </div>
          </div>
        </div>

        {/* Actions */}
        <div className="flex items-center justify-end gap-2 px-4 py-3 border-t border-line bg-app/70 shrink-0">
          <button type="button" onClick={onClose} className={btnGhostCls}>
            Cancel
          </button>
          <button
            type="button"
            onClick={handleSaveOnly}
            disabled={isLoading || !host || !username}
            className={btnSecondaryCls}
          >
            <Save className="h-3.5 w-3.5" />
            <span>Save</span>
          </button>
          <button
            type="submit"
            disabled={isLoading || !host || !username}
            className={btnPrimaryCls}
          >
            <span>{isLoading ? 'Connecting...' : 'Save & Connect'}</span>
            <ArrowRight className="h-3.5 w-3.5 stroke-[2]" />
          </button>
        </div>
      </form>
    </Dialog>
  );
};
