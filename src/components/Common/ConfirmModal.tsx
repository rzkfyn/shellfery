import React, { useId } from 'react';
import { AlertTriangle, Info, X } from 'lucide-react';
import { Dialog } from './Dialog';
import { btnDangerCls, btnPrimaryCls, btnSecondaryCls, iconBtnCls } from './ui';

interface ConfirmModalProps {
  isOpen: boolean;
  title: string;
  message: string;
  confirmLabel?: string;
  cancelLabel?: string;
  isDanger?: boolean;
  /** When true, hides the cancel button so the dialog acts as an in-app notice/alert. */
  isAlert?: boolean;
  onConfirm: () => void;
  onClose: () => void;
}

export const ConfirmModal: React.FC<ConfirmModalProps> = ({
  isOpen,
  title,
  message,
  confirmLabel = 'Confirm',
  cancelLabel = 'Cancel',
  isDanger = false,
  isAlert = false,
  onConfirm,
  onClose,
}) => {
  const titleId = useId();

  return (
    <Dialog
      isOpen={isOpen}
      onClose={onClose}
      ariaLabelledBy={titleId}
      maxWidthClass="max-w-sm"
      className="p-4"
    >
      <div className="flex items-center justify-between pb-3 border-b border-line">
        <div className="flex items-center gap-2 min-w-0">
          {isDanger ? (
            <AlertTriangle className="h-4 w-4 text-amber-400 shrink-0" />
          ) : (
            <Info className="h-4 w-4 text-indigo-400 shrink-0" />
          )}
          <h3 id={titleId} className="text-xs font-semibold text-white truncate">
            {title}
          </h3>
        </div>
        <button type="button" onClick={onClose} aria-label="Close" className={iconBtnCls}>
          <X className="h-3.5 w-3.5" />
        </button>
      </div>

      <p className="mt-3 text-xs text-slate-300 leading-relaxed">{message}</p>

      <div className="flex justify-end gap-2 mt-4 pt-3 border-t border-line">
        {!isAlert && (
          <button type="button" onClick={onClose} className={btnSecondaryCls}>
            {cancelLabel}
          </button>
        )}
        <button
          type="button"
          autoFocus
          onClick={onConfirm}
          className={isDanger ? btnDangerCls : btnPrimaryCls}
        >
          {confirmLabel}
        </button>
      </div>
    </Dialog>
  );
};
