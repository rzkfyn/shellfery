import { describe, it, expect, vi } from 'vitest';
import { handleDialogCloseEvent } from '../Dialog';

describe('Dialog native close-event handling', () => {
  it('reopens non-dismissible dialog with showModal() on unexpected native close', () => {
    const showModal = vi.fn();
    const onClose = vi.fn();
    const dialog = { open: false, showModal };

    const ignored = handleDialogCloseEvent({
      dialog,
      isOpen: true,
      dismissible: false,
      onClose,
    });

    expect(ignored).toBe(false);
    expect(showModal).toHaveBeenCalledTimes(1);
    expect(onClose).not.toHaveBeenCalled();
  });

  it('calls onClose on unexpected native close for dismissible dialogs', () => {
    const showModal = vi.fn();
    const onClose = vi.fn();
    const dialog = { open: false, showModal };

    const ignored = handleDialogCloseEvent({
      dialog,
      isOpen: true,
      dismissible: true,
      onClose,
    });

    expect(ignored).toBe(false);
    expect(onClose).toHaveBeenCalledTimes(1);
    expect(showModal).not.toHaveBeenCalled();
  });

  it('ignores stale close event fired asynchronously after close() + showModal() reopen (StrictMode / lock re-promote)', async () => {
    const queuedEvents: Array<() => void> = [];
    const onClose = vi.fn();

    const dialog = {
      open: true,
      close() {
        this.open = false;
        // Native Chromium/WebView2 queues `close` asynchronously.
        queuedEvents.push(() =>
          handleDialogCloseEvent({
            dialog,
            isOpen: true,
            dismissible: true,
            onClose,
          })
        );
      },
      showModal() {
        this.open = true;
      },
    };

    // Simulate StrictMode cleanup -> immediate re-run (or lock-gate re-promotion)
    dialog.close();
    dialog.showModal();
    expect(dialog.open).toBe(true);

    // Queued close event arrives later while dialog is already open again
    expect(queuedEvents).toHaveLength(1);
    queuedEvents[0]();

    expect(onClose).not.toHaveBeenCalled();
    expect(dialog.open).toBe(true);
  });

  it('ignores stale close event for non-dismissible dialog when already open again (no reopen loop)', () => {
    const showModal = vi.fn();
    const onClose = vi.fn();
    const dialog = { open: true, showModal };

    const ignored = handleDialogCloseEvent({
      dialog,
      isOpen: true,
      dismissible: false,
      onClose,
    });

    expect(ignored).toBe(true);
    expect(showModal).not.toHaveBeenCalled();
    expect(onClose).not.toHaveBeenCalled();
  });

  it('ignores close when React state is already closed (isOpen=false)', () => {
    const showModal = vi.fn();
    const onClose = vi.fn();
    const dialog = { open: false, showModal };

    const ignored = handleDialogCloseEvent({
      dialog,
      isOpen: false,
      dismissible: false,
      onClose,
    });

    expect(ignored).toBe(true);
    expect(showModal).not.toHaveBeenCalled();
    expect(onClose).not.toHaveBeenCalled();
  });
});
