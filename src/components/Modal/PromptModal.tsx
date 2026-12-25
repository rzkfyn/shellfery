import React, { useState, useEffect, useRef, useId } from 'react';
import { X } from 'lucide-react';
import { Dialog } from '../Common/Dialog';
import { btnDangerCls, btnPrimaryCls, btnSecondaryCls, iconBtnCls, inputCls } from '../Common/ui';

interface PromptModalProps {
  isOpen: boolean;
  title: string;
  message?: string;
  initialValue?: string;
  placeholder?: string;
  confirmLabel?: string;
  isDanger?: boolean;
  isConfirmOnly?: boolean;
  onConfirm: (value: string) => void;
  onClose: () => void;
}

export const PromptModal: React.FC<PromptModalProps> = ({
  isOpen,
  title,
  message,
  initialValue = '',
  placeholder = '',
  confirmLabel = 'Confirm',
  isDanger = false,
  isConfirmOnly = false,
  onConfirm,
  onClose,
}) => {
  const [value, setValue] = useState(initialValue);
  const inputRef = useRef<HTMLInputElement>(null);
  const titleId = useId();
  const inputId = useId();

  useEffect(() => {
    setValue(initialValue);
    if (isOpen && !isConfirmOnly) {
      setTimeout(() => {
        inputRef.current?.focus();
        inputRef.current?.select();
      }, 50);
    }
  }, [isOpen, initialValue, isConfirmOnly]);

  if (!isOpen) return null;

  const handleSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    if (!isConfirmOnly && !value.trim()) return;
    onConfirm(value.trim());
  };

  return (
    <Dialog
      isOpen={isOpen}
      onClose={onClose}
      ariaLabelledBy={titleId}
      maxWidthClass="max-w-sm"
      className="p-4"
    >
      <div className="flex items-center justify-between pb-3 border-b border-line">
        <h3 id={titleId} className="text-xs font-semibold uppercase tracking-wider text-slate-200">
          {title}
        </h3>
        <button type="button" onClick={onClose} aria-label="Close" className={iconBtnCls}>
          <X className="h-3.5 w-3.5" />
        </button>
      </div>

      <form onSubmit={handleSubmit} className="mt-3 space-y-3">
        {message && <p className="text-xs text-slate-300 leading-relaxed">{message}</p>}

        {!isConfirmOnly && (
          <div>
            <label htmlFor={inputId} className="sr-only">
              {title}
            </label>
            <input
              id={inputId}
              ref={inputRef}
              type="text"
              value={value}
              onChange={(e) => setValue(e.target.value)}
              placeholder={placeholder}
              className={`${inputCls} font-mono`}
            />
          </div>
        )}

        <div className="flex justify-end gap-2 pt-2">
          <button type="button" onClick={onClose} className={btnSecondaryCls}>
            Cancel
          </button>
          <button
            type="submit"
            className={isDanger ? btnDangerCls : btnPrimaryCls}
          >
            {confirmLabel}
          </button>
        </div>
      </form>
    </Dialog>
  );
};
