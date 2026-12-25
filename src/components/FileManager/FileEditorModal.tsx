import React, { useState, useEffect, useId } from 'react';
import { X, Save, Loader2, AlertCircle } from 'lucide-react';
import { CodeMirrorEditor } from './CodeMirrorEditor';
import { tauriApi } from '../../services/tauri';
import { Dialog } from '../Common/Dialog';
import { ConfirmModal } from '../Common/ConfirmModal';
import { btnPrimaryCls, iconBtnCls } from '../Common/ui';

interface FileEditorModalProps {
  isOpen: boolean;
  filePath: string;
  isRemote: boolean;
  sessionId?: string;
  onClose: () => void;
  onSaved?: () => void;
}

export const FileEditorModal: React.FC<FileEditorModalProps> = ({
  isOpen,
  filePath,
  isRemote,
  sessionId,
  onClose,
  onSaved,
}) => {
  const [content, setContent] = useState('');
  const [originalContent, setOriginalContent] = useState('');
  const [isLoading, setIsLoading] = useState(false);
  const [isSaving, setIsSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [showDiscardConfirm, setShowDiscardConfirm] = useState(false);
  const titleId = useId();

  const isDirty = content !== originalContent;
  const fileName = filePath.split(/[/\\]/).pop() || 'Untitled';

  useEffect(() => {
    if (!isOpen || !filePath) return;

    let isMounted = true;
    setIsLoading(true);
    setError(null);
    setShowDiscardConfirm(false);

    const loadContent = async () => {
      try {
        if (isRemote) {
          if (!sessionId) throw new Error('No active SSH session');
          const text = await tauriApi.sftpReadTextFile(sessionId, filePath);
          if (isMounted) {
            setContent(text);
            setOriginalContent(text);
          }
        } else {
          const text = await tauriApi.localReadTextFile(filePath);
          if (isMounted) {
            setContent(text);
            setOriginalContent(text);
          }
        }
      } catch (err: any) {
        if (isMounted) {
          setError(typeof err === 'string' ? err : err.message || 'Failed to load file content');
        }
      } finally {
        if (isMounted) {
          setIsLoading(false);
        }
      }
    };

    loadContent();

    return () => {
      isMounted = false;
    };
  }, [isOpen, filePath, isRemote, sessionId]);

  const handleSave = async () => {
    if (!isDirty || isSaving) return;
    setIsSaving(true);
    setError(null);

    try {
      if (isRemote) {
        if (!sessionId) throw new Error('No active SSH session');
        await tauriApi.sftpWriteTextFile(sessionId, filePath, content);
      } else {
        await tauriApi.localWriteTextFile(filePath, content);
      }
      setOriginalContent(content);
      if (onSaved) onSaved();
    } catch (err: any) {
      setError(typeof err === 'string' ? err : err.message || 'Failed to save file');
    } finally {
      setIsSaving(false);
    }
  };

  const requestClose = () => {
    if (isSaving) return;
    if (isDirty) {
      setShowDiscardConfirm(true);
    } else {
      onClose();
    }
  };

  if (!isOpen) return null;

  const lines = content.split('\n');

  return (
    <>
      <Dialog
        isOpen={isOpen}
        onClose={requestClose}
        dismissible={!isSaving}
        ariaLabelledBy={titleId}
        maxWidthClass="max-w-4xl"
        className="flex flex-col h-[min(85vh,calc(100vh-2rem))] bg-surface-subtle"
      >
        {/* Editor Top Bar */}
        <div className="flex items-center justify-between h-10 px-4 bg-app border-b border-line select-none shrink-0 gap-2">
          <div className="flex items-center gap-2 min-w-0 truncate">
            <span id={titleId} className="font-mono text-xs font-semibold text-slate-100 shrink-0">
              {fileName}
              {isDirty && <span className="text-amber-400 font-bold ml-1" title="Unsaved changes">*</span>}
            </span>
            <span className="text-xs text-slate-400 truncate">({filePath})</span>
          </div>

          <div className="flex items-center gap-2 shrink-0">
            <button
              type="button"
              onClick={handleSave}
              disabled={!isDirty || isSaving || isLoading}
              className={`${btnPrimaryCls} py-1 px-3`}
              title="Save (Ctrl+S)"
            >
              {isSaving ? (
                <Loader2 className="h-3.5 w-3.5 animate-spin" />
              ) : (
                <Save className="h-3.5 w-3.5" />
              )}
              <span>Save</span>
            </button>

            <button
              type="button"
              onClick={requestClose}
              aria-label="Close editor"
              className={iconBtnCls}
            >
              <X className="h-4 w-4" />
            </button>
          </div>
        </div>

        {/* Error notification banner */}
        {error && (
          <div
            role="alert"
            className="flex items-center gap-2 px-4 py-2 bg-rose-950/60 border-b border-rose-800 text-rose-300 text-xs font-mono shrink-0"
          >
            <AlertCircle className="h-4 w-4 shrink-0" />
            <span className="truncate">{error}</span>
          </div>
        )}

        {/* Editor Main Canvas */}
        <div className="flex flex-1 min-h-0 overflow-hidden relative font-mono text-xs leading-5">
          {isLoading ? (
            <div className="flex flex-1 items-center justify-center gap-2 text-slate-300">
              <Loader2 className="h-4 w-4 animate-spin text-indigo-400" />
              <span>Loading file contents...</span>
            </div>
          ) : (
            <CodeMirrorEditor
              value={content}
              filePath={filePath}
              onChange={setContent}
              onSave={handleSave}
            />
          )}
        </div>

        {/* Editor Status Bar */}
        <div className="flex items-center justify-between h-6 px-3 bg-app border-t border-line text-[11px] text-slate-400 font-mono select-none shrink-0">
          <div>
            {lines.length} lines | {content.length} characters
          </div>
          <div>UTF-8 | LF</div>
        </div>
      </Dialog>

      <ConfirmModal
        isOpen={showDiscardConfirm}
        title="Unsaved Changes"
        message="You have unsaved changes. Discard and close this file?"
        confirmLabel="Discard & Close"
        isDanger
        onConfirm={() => {
          setShowDiscardConfirm(false);
          onClose();
        }}
        onClose={() => setShowDiscardConfirm(false)}
      />
    </>
  );
};
