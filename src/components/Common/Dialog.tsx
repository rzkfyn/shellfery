import React, { useEffect, useRef } from 'react';

export interface DialogProps {
  isOpen: boolean;
  onClose?: () => void;
  /** When false, Escape and backdrop click do not close the dialog (e.g. AppLockOverlay, required consent). */
  dismissible?: boolean;
  /** Marks the dialog as the security lock gate so it always stays above all other open dialogs. */
  isLockGate?: boolean;
  /** ID of the element labelling the dialog. */
  ariaLabelledBy?: string;
  /** Accessible label when no visible title ID is provided. */
  ariaLabel?: string;
  /** Additional classes for the inner dialog panel. */
  className?: string;
  /** Backdrop opacity/blur customization. */
  backdropClassName?: string;
  /** Maximum width utility (e.g. "max-w-md"). */
  maxWidthClass?: string;
  children: React.ReactNode;
}

export interface HandleDialogCloseParams {
  dialog: { open?: boolean; showModal?: () => void } | null;
  isOpen: boolean;
  dismissible: boolean;
  onClose?: () => void;
}

/**
 * Handles the native <dialog> `close` event.
 * Because Chromium/WebView2 dispatches `close` asynchronously, any event arriving
 * after the dialog has already reopened (e.g. StrictMode double-effect or lock-gate
 * re-promotion) has `dialog.open === true` and is ignored as stale.
 * Returns true if the event was ignored as stale.
 */
export function handleDialogCloseEvent({
  dialog,
  isOpen,
  dismissible,
  onClose,
}: HandleDialogCloseParams): boolean {
  if (!dialog || dialog.open || !isOpen) {
    return true;
  }

  if (!dismissible) {
    if (typeof dialog.showModal === 'function') {
      try {
        dialog.showModal();
      } catch {
        // Ignore if environment does not support showModal or already open
      }
    }
    return false;
  }

  onClose?.();
  return false;
}

/**
 * Shared accessible modal wrapper built on the native <dialog> element with showModal().
 * - Provides native focus trapping, inert background, and top-layer stacking.
 * - Restores focus to the triggering element on close.
 * - Handles native `close` events to prevent WebView2 repeated-Escape bypass.
 * - Prevents closing when text selection starts inside the dialog and ends on the backdrop.
 * - Keeps security lock gates (isLockGate) above all other stacked dialogs.
 */
export const Dialog: React.FC<DialogProps> = ({
  isOpen,
  onClose,
  dismissible = true,
  isLockGate = false,
  ariaLabelledBy,
  ariaLabel,
  className = '',
  backdropClassName = '',
  maxWidthClass = 'max-w-md',
  children,
}) => {
  const dialogRef = useRef<HTMLDialogElement>(null);
  const previousFocusRef = useRef<HTMLElement | null>(null);
  const mouseDownOnBackdropRef = useRef(false);
  const isOpenRef = useRef(isOpen);
  isOpenRef.current = isOpen;

  useEffect(() => {
    if (!isOpen) return;
    const dialog = dialogRef.current;
    if (!dialog) return;

    if (typeof document !== 'undefined') {
      previousFocusRef.current = document.activeElement as HTMLElement | null;
    }

    if (typeof dialog.showModal === 'function' && !dialog.open) {
      try {
        dialog.showModal();
      } catch {
        // Ignore if already open or unsupported in test environment
      }
    }

    // If a non-lock dialog opened while a lock gate is open, re-promote the lock gate to top layer.
    // Its queued async `close` event will see `lockDialog.open === true` and be ignored as stale.
    if (!isLockGate && typeof document !== 'undefined') {
      const lockDialog = document.querySelector('dialog[data-lock-gate="true"][open]') as HTMLDialogElement | null;
      if (lockDialog && typeof lockDialog.close === 'function' && typeof lockDialog.showModal === 'function') {
        try {
          lockDialog.close();
          lockDialog.showModal();
        } catch {
          // Ignore
        }
      }
    }

    // Initial focus: respect autofocus attribute if present; otherwise keep focus inside the dialog.
    if (!isLockGate && typeof dialog.querySelector === 'function') {
      const autoFocused = dialog.querySelector('[autofocus], [data-autofocus]') as HTMLElement | null;
      if (autoFocused && typeof autoFocused.focus === 'function') {
        autoFocused.focus();
      }
    }

    return () => {
      if (typeof dialog.close === 'function' && dialog.open) {
        try {
          dialog.close();
        } catch {
          // Ignore
        }
      }
      const prev = previousFocusRef.current;
      previousFocusRef.current = null;
      if (prev && typeof prev.focus === 'function' && document.contains(prev)) {
        try {
          prev.focus();
        } catch {
          // Ignore
        }
      }
    };
  }, [isOpen, isLockGate]);

  if (!isOpen) return null;

  const handleCancel = (e: React.SyntheticEvent<HTMLDialogElement>) => {
    e.preventDefault();
    e.stopPropagation();
    if (dismissible && onClose) {
      onClose();
    }
  };

  const handleClose = () => {
    handleDialogCloseEvent({
      dialog: dialogRef.current,
      isOpen: isOpenRef.current,
      dismissible,
      onClose,
    });
  };

  const handleMouseDown = (e: React.MouseEvent<HTMLDialogElement>) => {
    mouseDownOnBackdropRef.current = e.target === dialogRef.current;
  };

  const handleClick = (e: React.MouseEvent<HTMLDialogElement>) => {
    const startedOnBackdrop = mouseDownOnBackdropRef.current;
    mouseDownOnBackdropRef.current = false;
    if (dismissible && startedOnBackdrop && e.target === dialogRef.current && onClose) {
      onClose();
    }
  };

  const handleKeyDown = (e: React.KeyboardEvent<HTMLDialogElement>) => {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      if (dismissible && onClose) {
        onClose();
      }
    }
  };

  return (
    <dialog
      ref={dialogRef}
      role="dialog"
      aria-modal="true"
      aria-labelledby={ariaLabelledBy}
      aria-label={ariaLabel}
      data-lock-gate={isLockGate ? 'true' : undefined}
      onCancel={handleCancel}
      onClose={handleClose}
      onMouseDown={handleMouseDown}
      onClick={handleClick}
      onKeyDown={handleKeyDown}
      className={`m-auto w-[calc(100%-2rem)] ${maxWidthClass} max-h-[calc(100vh-2rem)] bg-transparent p-0 text-slate-200 outline-none overflow-visible ${
        isLockGate ? 'z-[100] shellfery-dialog-lock' : 'z-50 shellfery-dialog'
      } ${backdropClassName}`}
    >
      <div
        className={`w-full max-h-[calc(100vh-2rem)] overflow-hidden rounded-xl bg-surface-subtle border border-line shadow-2xl text-slate-200 ${className}`}
      >
        {children}
      </div>
    </dialog>
  );
};
