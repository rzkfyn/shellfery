import React, { useState, useId } from 'react';
import { SavedConnection, SessionConfig } from '../../types';
import { X, ArrowRight, Lock, Key, Server } from 'lucide-react';
import { Dialog } from '../Common/Dialog';
import { btnGhostCls, btnPrimaryCls, iconBtnCls, inputCls } from '../Common/ui';

interface ConnectModalProps {
  isOpen: boolean;
  connection: SavedConnection | null;
  onClose: () => void;
  onConnect: (config: SessionConfig) => Promise<void>;
  isLoading: boolean;
  error: string | null;
}

export const ConnectModal: React.FC<ConnectModalProps> = ({
  isOpen,
  connection,
  onClose,
  onConnect,
  isLoading,
  error,
}) => {
  const [password, setPassword] = useState('');
  const [passphrase, setPassphrase] = useState('');
  const titleId = useId();
  const fieldId = useId();

  React.useEffect(() => {
    if (connection) {
      setPassword(connection.password || '');
      setPassphrase(connection.passphrase || '');
    }
  }, [connection]);

  if (!isOpen || !connection) return null;

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    await onConnect({
      name: connection.name,
      host: connection.host,
      port: connection.port,
      username: connection.username,
      authType: connection.authType,
      password: connection.authType === 'password' ? password : undefined,
      privateKeyPath: connection.authType === 'key' ? connection.privateKeyPath : undefined,
      passphrase: connection.authType === 'key' && passphrase ? passphrase : undefined,
      bookmarks: connection.bookmarks,
      quickCommands: connection.quickCommands,
    });
  };

  return (
    <Dialog
      isOpen={isOpen}
      onClose={onClose}
      ariaLabelledBy={titleId}
      maxWidthClass="max-w-sm"
      className="bg-surface select-none"
    >
      {/* Header */}
      <div className="flex items-center justify-between border-b border-line bg-app px-4 py-3">
        <div className="flex items-center gap-2.5 min-w-0">
          <div className="flex h-7 w-7 items-center justify-center rounded-md bg-indigo-500/15 text-indigo-400 shrink-0">
            <Server className="h-3.5 w-3.5" />
          </div>
          <div className="min-w-0">
            <h3 id={titleId} className="truncate text-xs font-semibold text-slate-100">
              {connection.name}
            </h3>
            <p className="truncate text-[11px] font-mono text-slate-400">
              {connection.username}@{connection.host}:{connection.port}
            </p>
          </div>
        </div>
        <button type="button" onClick={onClose} aria-label="Close" className={iconBtnCls}>
          <X className="h-3.5 w-3.5" />
        </button>
      </div>

      {/* Credentials */}
      <form onSubmit={handleSubmit} className="p-4 space-y-3.5">
        {error && (
          <div
            role="alert"
            className="p-2.5 rounded-md bg-rose-950/40 border border-rose-800 text-rose-300 text-xs"
          >
            {error}
          </div>
        )}

        {connection.authType === 'password' ? (
          <div>
            <label htmlFor={fieldId} className="flex items-center gap-1.5 mb-1 text-xs font-medium text-slate-300">
              <Lock className="h-3 w-3" />
              <span>Password</span>
            </label>
            <input
              id={fieldId}
              type="password"
              autoFocus
              value={password}
              onChange={(e) => setPassword(e.target.value)}
              className={inputCls}
            />
          </div>
        ) : (
          <div>
            <label htmlFor={fieldId} className="flex items-center gap-1.5 mb-1 text-xs font-medium text-slate-300">
              <Key className="h-3 w-3" />
              <span>Passphrase (Optional)</span>
            </label>
            <input
              id={fieldId}
              type="password"
              autoFocus
              value={passphrase}
              onChange={(e) => setPassphrase(e.target.value)}
              placeholder="Leave blank if unencrypted"
              className={inputCls}
            />
          </div>
        )}

        <div className="flex items-center justify-end gap-2 pt-3 border-t border-line">
          <button type="button" onClick={onClose} className={btnGhostCls}>
            Cancel
          </button>
          <button type="submit" disabled={isLoading} className={btnPrimaryCls}>
            <span>{isLoading ? 'Connecting...' : 'Connect'}</span>
            <ArrowRight className="h-3.5 w-3.5 stroke-[2]" />
          </button>
        </div>
      </form>
    </Dialog>
  );
};
