import React from 'react';
import { useTransferStore, isFinished, Transfer } from '../../stores/transferStore';
import { ArrowDownRight, ArrowUpRight, Check, AlertCircle, Ban, X } from 'lucide-react';

const formatBytes = (bytes: number) => {
  if (bytes <= 0) return '0 B';
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  const i = Math.min(units.length - 1, Math.floor(Math.log(bytes) / Math.log(1024)));
  return `${parseFloat((bytes / 1024 ** i).toFixed(1))} ${units[i]}`;
};

/** "n of m files" (plus bytes when every size is known) for the batches still running. */
const summarize = (list: Transfer[]) => {
  const activeBatches = new Set(list.filter((t) => !isFinished(t.status)).map((t) => t.batchId));
  const scope = activeBatches.size > 0 ? list.filter((t) => activeBatches.has(t.batchId)) : list;
  const done = scope.filter((t) => isFinished(t.status)).length;
  const bytesKnown = scope.every((t) => !t.isDir && t.totalBytes > 0);
  const bytes = bytesKnown
    ? ` · ${formatBytes(scope.reduce((n, t) => n + t.bytesTransferred, 0))} of ${formatBytes(
        scope.reduce((n, t) => n + t.totalBytes, 0)
      )}`
    : '';
  return `${done} of ${scope.length} files${bytes}`;
};

export const TransferDrawer: React.FC = () => {
  const { transfers, cancelTransfer, cancelAll, clearCompleted } = useTransferStore();
  const list = Object.values(transfers);

  if (list.length === 0) return null;

  const activeCount = list.filter((t) => !isFinished(t.status)).length;

  return (
    <div className="flex flex-col border-t border-line bg-surface-subtle text-xs text-slate-300 max-h-40 overflow-y-auto select-none">
      {/* Drawer Header */}
      <div className="@container flex h-[26px] shrink-0 items-center justify-between gap-2 px-3 bg-app border-b border-line text-xs text-slate-400">
        <div className="flex min-w-0 items-center gap-2 whitespace-nowrap">
          <span className="@max-[520px]:hidden font-semibold text-slate-200 uppercase tracking-wider text-xs">
            File Transfers
          </span>
          {activeCount > 0 && (
            <span className="rounded bg-indigo-500/20 border border-indigo-500/40 px-1.5 py-0.2 text-[11px] text-indigo-300 font-mono">
              {activeCount} active
            </span>
          )}
          <span className="truncate font-mono text-slate-400" role="status" title={summarize(list)}>
            {summarize(list)}
          </span>
        </div>
        <div className="flex shrink-0 items-center gap-1 whitespace-nowrap">
        {activeCount > 0 && (
          <button
            type="button"
            onClick={cancelAll}
            className="text-xs text-rose-300 hover:text-white px-2 py-0.5 rounded hover:bg-rose-600 cursor-pointer transition-colors"
          >
            Cancel All
          </button>
        )}
        <button
          type="button"
          onClick={clearCompleted}
          className="text-xs text-slate-400 hover:text-white px-2 py-0.5 rounded hover:bg-surface-hover cursor-pointer transition-colors"
        >
          Clear Finished
        </button>
        </div>
      </div>

      {/* Transfer Rows */}
      <div className="divide-y divide-line">
        {list.map((t) => {
          const isDownload = t.transferId.startsWith('dl');
          return (
            <div key={t.transferId} className="flex items-center justify-between px-3 py-1.5 hover:bg-surface transition-colors">
              <div className="flex items-center gap-2 truncate flex-1 pr-4">
                {isDownload ? (
                  <ArrowDownRight className="h-3.5 w-3.5 text-sky-400 shrink-0" />
                ) : (
                  <ArrowUpRight className="h-3.5 w-3.5 text-emerald-400 shrink-0" />
                )}
                <span className="truncate font-mono text-xs text-slate-200">{t.fileName}</span>
                <span className="text-xs font-mono text-slate-500 shrink-0">
                  {t.status === 'pending'
                    ? 'Queued'
                    : t.status === 'cancelled'
                    ? 'Cancelled'
                    : `${Math.round(t.percentage)}%`}
                </span>
              </div>

              <div className="flex items-center gap-3 shrink-0">
                <div
                  role="progressbar"
                  aria-label={`${t.fileName} progress`}
                  aria-valuemin={0}
                  aria-valuemax={100}
                  aria-valuenow={Math.round(t.percentage)}
                  className="w-24 bg-app h-1.5 rounded-full overflow-hidden border border-line">
                  <div
                    className={`h-full transition-[width,background-color] duration-300 ${
                      t.status === 'completed'
                        ? 'bg-emerald-400'
                        : t.status === 'failed'
                        ? 'bg-rose-500'
                        : 'bg-indigo-500'
                    }`}
                    style={{ width: `${Math.min(100, t.percentage)}%` }}
                  />
                </div>

                {t.status === 'completed' && (
                  <Check className="h-3.5 w-3.5 text-emerald-400" />
                )}
                {t.status === 'failed' && (
                  <span title={t.error} role="img" aria-label={`Failed: ${t.error || 'unknown error'}`}>
                    <AlertCircle className="h-3.5 w-3.5 text-rose-400" />
                  </span>
                )}
                {t.status === 'cancelled' && <Ban className="h-3.5 w-3.5 text-slate-500" aria-hidden />}
                {(t.status === 'transferring' || t.status === 'pending') && (
                  <button
                    type="button"
                    onClick={() => cancelTransfer(t.transferId)}
                    className="p-1 rounded text-slate-500 hover:text-rose-400 cursor-pointer transition-colors"
                    title="Cancel transfer"
                    aria-label={`Cancel ${t.fileName}`}
                  >
                    <X className="h-3 w-3" />
                  </button>
                )}
              </div>
            </div>
          );
        })}
      </div>
    </div>
  );
};
