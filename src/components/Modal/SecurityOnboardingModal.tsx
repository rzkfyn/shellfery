import React, { useState, useEffect, useId } from 'react';
import { ShieldCheck, Fingerprint, Smartphone, X, AlertCircle, ArrowRight, Check, Copy, KeyRound } from 'lucide-react';
import { useBiometricStore } from '../../stores/biometricStore';
import { tauriApi } from '../../services/tauri';
import { getBiometricName, isMac } from '../../utils/platform';
import { Dialog } from '../Common/Dialog';
import { btnSecondaryCls, iconBtnCls, focusRingCls } from '../Common/ui';

interface SecurityOnboardingModalProps {
  isOpen: boolean;
  onClose: () => void;
  onSuccess: () => void;
  onSetupTotp: () => void;
  onConnectTransient?: () => void;
  canConnectTransient: boolean;
}

export interface EnableBiometricResult {
  ok: boolean;
  codes?: string[];
  error?: string;
}

/**
 * Verifies biometrics, generates emergency recovery codes, and only enables biometric lock
 * once recovery codes are successfully generated.
 */
export async function enableBiometricWithRecoveryCodes(deps: {
  bioName: string;
  authenticate: (reason: string) => Promise<boolean>;
  generateCodes: () => Promise<string[]>;
  setEnabled: (enabled: boolean) => void;
}): Promise<EnableBiometricResult> {
  const verified = await deps.authenticate(`Enable ${deps.bioName} / Passkey for ShellFerry`);
  if (!verified) {
    return { ok: false, error: 'Biometric verification cancelled or failed.' };
  }

  let codes: string[];
  try {
    codes = await deps.generateCodes();
  } catch (err: any) {
    deps.setEnabled(false);
    return {
      ok: false,
      error: err?.message || 'Failed to generate emergency recovery codes. Biometric lock was not enabled.',
    };
  }

  if (!codes || codes.length === 0) {
    deps.setEnabled(false);
    return {
      ok: false,
      error: 'Failed to generate emergency recovery codes. Biometric lock was not enabled.',
    };
  }

  deps.setEnabled(true);
  return { ok: true, codes };
}

export const SecurityOnboardingModal: React.FC<SecurityOnboardingModalProps> = ({
  isOpen,
  onClose,
  onSuccess,
  onSetupTotp,
  onConnectTransient,
  canConnectTransient,
}) => {
  const { isAvailable, checkAvailability, authenticate, setEnabled } = useBiometricStore();
  const [isLoading, setIsLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [backupCodes, setBackupCodes] = useState<string[] | null>(null);
  const [copied, setCopied] = useState(false);
  const titleId = useId();

  useEffect(() => {
    if (isOpen) {
      checkAvailability();
      setError(null);
      setBackupCodes(null);
      setCopied(false);
    }
  }, [isOpen, checkAvailability]);

  if (!isOpen) return null;

  const handleEnableBiometric = async () => {
    const bioName = getBiometricName();
    if (!isAvailable) {
      setError(
        `Biometric authentication not configured in OS. Set up ${bioName} in System Settings.`
      );
      return;
    }
    setIsLoading(true);
    setError(null);
    try {
      const result = await enableBiometricWithRecoveryCodes({
        bioName,
        authenticate,
        generateCodes: () => tauriApi.totpGenerateEmergencyRecoveryCodes(),
        setEnabled,
      });
      if (!result.ok) {
        setError(result.error || 'Biometric setup failed.');
        return;
      }
      if (result.codes && result.codes.length > 0) {
        setBackupCodes(result.codes);
        return;
      }
      onSuccess();
    } catch (err: any) {
      setEnabled(false);
      setError(err?.message || 'Biometric setup failed.');
    } finally {
      setIsLoading(false);
    }
  };

  const handleCopyCodes = () => {
    if (!backupCodes) return;
    navigator.clipboard.writeText(backupCodes.join('\n'));
    setCopied(true);
    setTimeout(() => setCopied(false), 2000);
  };

  return (
    <Dialog
      isOpen={isOpen}
      onClose={backupCodes ? undefined : onClose}
      dismissible={!backupCodes}
      ariaLabelledBy={titleId}
      maxWidthClass="max-w-md"
      className="p-6 space-y-5 overflow-y-auto select-none"
    >
      {backupCodes ? (
        <div className="space-y-4">
          <div className="flex items-center justify-between pb-3 border-b border-line">
            <div className="flex items-center gap-2">
              <div className="flex h-8 w-8 items-center justify-center rounded-lg bg-emerald-500/10 text-emerald-400 border border-emerald-500/20">
                <KeyRound className="h-4 w-4" />
              </div>
              <div>
                <h3 id={titleId} className="text-xs font-semibold text-white uppercase tracking-wider">
                  Emergency Recovery Codes
                </h3>
                <p className="text-xs text-emerald-400">{getBiometricName()} active</p>
              </div>
            </div>
          </div>

          <p className="text-xs text-slate-300 leading-relaxed">
            Save these 8 one-time emergency recovery codes. If your system credentials or TPM reset ever clears {getBiometricName()}, enter any code on the lock screen to regain access:
          </p>

          <div className="grid grid-cols-2 gap-2 p-3 rounded bg-app border border-line font-mono text-xs text-slate-200">
            {backupCodes.map((code, idx) => (
              <div key={idx} className="text-center py-1 bg-surface-subtle rounded border border-line">
                {code}
              </div>
            ))}
          </div>

          <div className="flex justify-between items-center pt-2">
            <button type="button" onClick={handleCopyCodes} className={btnSecondaryCls}>
              {copied ? <Check className="h-3.5 w-3.5 text-emerald-400" /> : <Copy className="h-3.5 w-3.5" />}
              <span>{copied ? 'Copied!' : 'Copy All Codes'}</span>
            </button>
            <button
              type="button"
              onClick={onSuccess}
              className="px-4 py-1.5 text-xs font-semibold rounded-md bg-emerald-600 hover:bg-emerald-500 text-white transition-colors cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-emerald-400"
            >
              Done
            </button>
          </div>
        </div>
      ) : (
        <>
          <div className="flex items-center justify-between pb-3 border-b border-line">
            <div className="flex items-center gap-2">
              <div className="flex h-8 w-8 items-center justify-center rounded-lg bg-indigo-500/10 text-indigo-400 border border-indigo-500/20">
                <ShieldCheck className="h-4 w-4" />
              </div>
              <div>
                <h3 id={titleId} className="text-xs font-semibold text-white uppercase tracking-wider">
                  Setup App Protection
                </h3>
                <p className="text-xs text-slate-400">Required before saving credentials to disk</p>
              </div>
            </div>
            <button type="button" onClick={onClose} aria-label="Close" className={iconBtnCls}>
              <X className="h-4 w-4" />
            </button>
          </div>

          <p className="text-xs text-slate-300 leading-relaxed">
            ShellFerry requires at least one protection method enabled to securely store passwords and keys on your computer. Choose how you want to unlock:
          </p>

          {error && (
            <div
              role="alert"
              className="flex items-center gap-1.5 text-xs text-rose-300 bg-rose-950/40 p-2.5 rounded border border-rose-800/40"
            >
              <AlertCircle className="h-3.5 w-3.5 shrink-0 text-rose-400" />
              <span>{error}</span>
            </div>
          )}

          <div className="space-y-3">
            {/* Option A: Biometrics */}
            <button
              type="button"
              onClick={handleEnableBiometric}
              disabled={isLoading}
              className={`w-full p-3 rounded-lg text-left transition-colors cursor-pointer group flex items-start gap-3 ${focusRingCls} ${
                isAvailable
                  ? 'bg-emerald-950/30 border border-emerald-700/50 hover:border-emerald-500'
                  : 'bg-app border border-line hover:border-slate-500 opacity-90'
              }`}
            >
              <div
                className={`flex h-9 w-9 items-center justify-center rounded-lg border shrink-0 transition-transform ${
                  isAvailable
                    ? 'bg-emerald-500/10 text-emerald-400 border-emerald-500/20'
                    : 'bg-slate-800/40 text-slate-400 border-slate-700/40'
                }`}
              >
                <Fingerprint className="h-5 w-5" />
              </div>
              <div className="flex-1 min-w-0">
                <div className="flex items-center justify-between gap-2">
                  <span className={`text-xs font-semibold ${isAvailable ? 'text-emerald-300' : 'text-slate-200'}`}>
                    {getBiometricName()} / Passkey
                  </span>
                  <span
                    className={`text-[11px] px-1.5 py-0.5 rounded font-medium ${
                      isAvailable
                        ? 'bg-emerald-500/20 text-emerald-300'
                        : 'bg-slate-700/50 text-slate-300'
                    }`}
                  >
                    {isAvailable ? 'Fastest' : 'Requires OS Setup'}
                  </span>
                </div>
                <p className="text-xs text-slate-400 mt-0.5">
                  {isAvailable
                    ? isMac
                      ? 'Unlock instantly using Touch ID or system passphrase.'
                      : 'Unlock instantly using Windows Hello PIN, facial recognition, or fingerprint.'
                    : `Not configured. Set up ${getBiometricName()} in System Settings.`}
                </p>
              </div>
            </button>

            {/* Option B: TOTP Authenticator */}
            <button
              type="button"
              onClick={onSetupTotp}
              disabled={isLoading}
              className={`w-full p-3 rounded-lg bg-app border border-line hover:border-indigo-500/60 text-left transition-colors cursor-pointer group flex items-start gap-3 ${focusRingCls}`}
            >
              <div className="flex h-9 w-9 items-center justify-center rounded-lg bg-indigo-500/10 text-indigo-400 border border-indigo-500/20 shrink-0">
                <Smartphone className="h-5 w-5" />
              </div>
              <div className="flex-1 min-w-0">
                <span className="text-xs font-semibold text-slate-100">
                  2FA Authenticator App
                </span>
                <p className="text-xs text-slate-400 mt-0.5">
                  Scan QR code with Google Authenticator, Aegis, or 1Password.
                </p>
              </div>
            </button>
          </div>

          {canConnectTransient && onConnectTransient && (
            <div className="pt-2 border-t border-line flex items-center justify-between gap-2">
              <span className="text-xs text-slate-400">Just doing a quick test?</span>
              <button
                type="button"
                onClick={onConnectTransient}
                className={`text-xs text-indigo-400 hover:text-indigo-300 flex items-center gap-1 font-medium cursor-pointer rounded ${focusRingCls}`}
              >
                <span>Connect without saving</span>
                <ArrowRight className="h-3 w-3" />
              </button>
            </div>
          )}
        </>
      )}
    </Dialog>
  );
};
