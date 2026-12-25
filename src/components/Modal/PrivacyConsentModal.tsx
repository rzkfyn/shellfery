import React from 'react';
import { Shield, CheckCircle2, XCircle } from 'lucide-react';
import { useSettingsStore } from '../../stores/settingsStore';
import { Dialog } from '../Common/Dialog';
import { btnPrimaryCls, btnSecondaryCls } from '../Common/ui';

export const PRIVACY_STORAGE_KEY = 'shellferry_privacy_acknowledged';

interface PrivacyConsentModalProps {
  isOpen: boolean;
  onClose: () => void;
}

export const PrivacyConsentModal: React.FC<PrivacyConsentModalProps> = ({ isOpen, onClose }) => {
  const titleId = 'privacy-consent-title';

  if (!isOpen) return null;

  const handleAllow = () => {
    useSettingsStore.getState().updateSetting('sendCrashReports', true);
    if (typeof localStorage !== 'undefined') {
      localStorage.setItem(PRIVACY_STORAGE_KEY, 'acknowledged');
    }
    onClose();
  };

  const handleDisable = () => {
    useSettingsStore.getState().updateSetting('sendCrashReports', false);
    if (typeof localStorage !== 'undefined') {
      localStorage.setItem(PRIVACY_STORAGE_KEY, 'acknowledged');
    }
    onClose();
  };

  return (
    <Dialog
      isOpen={isOpen}
      dismissible={false}
      ariaLabelledBy={titleId}
      maxWidthClass="max-w-lg"
      className="p-6 overflow-y-auto"
    >
      {/* Header */}
      <div className="flex items-center gap-3 pb-4 border-b border-line">
        <div className="flex h-10 w-10 items-center justify-center rounded-lg bg-indigo-500/10 border border-indigo-500/20 text-indigo-400 shrink-0">
          <Shield className="h-5 w-5" />
        </div>
        <div>
          <h3 id={titleId} className="text-base font-semibold text-white">
            Privacy & Diagnostic Telemetry
          </h3>
          <p className="text-xs text-slate-400 mt-0.5">
            Transparent, privacy-preserving error reporting for ShellFerry
          </p>
        </div>
      </div>

      {/* Content */}
      <div className="py-4 space-y-4 text-xs leading-relaxed">
        <p className="text-slate-300">
          ShellFerry includes an optional diagnostic reporting mechanism designed to catch unexpected crashes
          and improve app stability. Before telemetry is sent, all data undergoes client-side sanitization.
        </p>

        <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
          {/* What is collected */}
          <div className="rounded-lg bg-app border border-line p-3 space-y-2">
            <div className="flex items-center gap-1.5 font-medium text-emerald-400">
              <CheckCircle2 className="h-3.5 w-3.5 shrink-0" />
              <span>What is collected:</span>
            </div>
            <ul className="text-slate-300 space-y-1 list-disc list-inside text-xs">
              <li>Anonymous error stack traces</li>
              <li>Operating system type & platform</li>
              <li>Application version</li>
              <li>Error location (component / line)</li>
            </ul>
          </div>

          {/* What is NEVER collected */}
          <div className="rounded-lg bg-app border border-line p-3 space-y-2">
            <div className="flex items-center gap-1.5 font-medium text-rose-400">
              <XCircle className="h-3.5 w-3.5 shrink-0" />
              <span>What is NEVER collected:</span>
            </div>
            <ul className="text-slate-300 space-y-1 list-disc list-inside text-xs">
              <li>SSH keys & certificates</li>
              <li>Credentials & vault passwords</li>
              <li>IP addresses (redacted to <code className="text-slate-300">[IP]</code>)</li>
              <li>Terminal commands & session output</li>
              <li>Local usernames (redacted to <code className="text-slate-300">[USER]</code>)</li>
            </ul>
          </div>
        </div>

        <p className="text-xs text-slate-400 italic">
          You can change this choice at any time in Settings -&gt; Security & Privacy.
        </p>
      </div>

      {/* Actions */}
      <div className="flex flex-col-reverse sm:flex-row items-center justify-end gap-2.5 pt-4 border-t border-line">
        <button
          type="button"
          onClick={handleDisable}
          className={`${btnSecondaryCls} w-full sm:w-auto py-2`}
        >
          Disable Diagnostics
        </button>
        <button
          type="button"
          autoFocus
          onClick={handleAllow}
          className={`${btnPrimaryCls} w-full sm:w-auto py-2`}
        >
          Allow Diagnostic Reports (Recommended)
        </button>
      </div>
    </Dialog>
  );
};
