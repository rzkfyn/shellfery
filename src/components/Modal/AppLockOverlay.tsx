import React, { useState, useEffect } from 'react';
import { Lock, ArrowRight, AlertCircle, Fingerprint } from 'lucide-react';
import { tauriApi } from '../../services/tauri';
import { useBiometricStore } from '../../stores/biometricStore';
import { getBiometricName } from '../../utils/platform';
import { Dialog } from '../Common/Dialog';
import { btnPrimaryCls, inputCls } from '../Common/ui';

interface AppLockOverlayProps {
  isOpen: boolean;
  onUnlock: () => void;
  /** Error surfaced when security config failed to load on startup. */
  initialError?: string | null;
  /** Whether TOTP authenticator lock is enabled. */
  totpEnabled?: boolean;
  /** Whether emergency/backup recovery codes exist. */
  hasBackupCodes?: boolean;
}

export const AppLockOverlay: React.FC<AppLockOverlayProps> = ({
  isOpen,
  onUnlock,
  initialError = null,
  totpEnabled = true,
  hasBackupCodes = false,
}) => {
  const [code, setCode] = useState('');
  const [error, setError] = useState<string | null>(null);
  const [isLoading, setIsLoading] = useState(false);
  const [isBiometricLoading, setIsBiometricLoading] = useState(false);
  const titleId = 'app-lock-title';
  const inputId = 'app-lock-code';

  const { isAvailable, isEnabled, checkAvailability, authenticate } = useBiometricStore();

  useEffect(() => {
    if (isOpen) {
      checkAvailability();
    }
  }, [isOpen, checkAvailability]);

  if (!isOpen) return null;

  const handleBiometricUnlock = async () => {
    setIsBiometricLoading(true);
    setError(null);
    try {
      const bioName = getBiometricName();
      const verified = await authenticate('Unlock ShellFerry');
      if (verified) {
        setCode('');
        setError(null);
        onUnlock();
      } else {
        setError(`${bioName} verification cancelled or failed.`);
      }
    } catch (err: any) {
      setError(err?.message || 'Biometric hardware unavailable. Enter backup code below.');
    } finally {
      setIsBiometricLoading(false);
    }
  };

  const validateCode = async (inputCode: string, isAutoSubmit = false) => {
    const trimmed = inputCode.trim();
    if (!trimmed) return;

    if (!isAutoSubmit) {
      setIsLoading(true);
      setError(null);
    }

    try {
      const valid = await tauriApi.totpValidateLogin(trimmed);
      if (valid) {
        setCode('');
        setError(null);
        onUnlock();
      } else if (!isAutoSubmit) {
        setError('Invalid authentication code or backup recovery code.');
      }
    } catch (err: any) {
      if (!isAutoSubmit) {
        setError(err?.message || 'Validation failed');
      }
    } finally {
      if (!isAutoSubmit) {
        setIsLoading(false);
      }
    }
  };

  const handleUnlock = async (e: React.FormEvent) => {
    e.preventDefault();
    await validateCode(code, false);
  };

  const handleChange = (e: React.ChangeEvent<HTMLInputElement>) => {
    const val = e.target.value;
    setCode(val);
    if (error) setError(null);

    const clean = val.replace(/[\s-]/g, '');
    if (clean.length === 6 && /^\d{6}$/.test(clean)) {
      validateCode(clean, true);
    } else if (clean.length === 8 && /^[A-Za-z0-9]{8}$/.test(clean)) {
      validateCode(val.trim(), true);
    }
  };

  const displayError = error || initialError;
  const isBiometricOnly = !initialError && !totpEnabled && !hasBackupCodes;
  const showBiometric = isAvailable && isEnabled;

  return (
    <Dialog
      isOpen={isOpen}
      dismissible={false}
      isLockGate
      ariaLabelledBy={titleId}
      maxWidthClass="max-w-sm"
      className="p-6 text-center space-y-4 select-none"
    >
      <div className="mx-auto flex h-14 w-14 items-center justify-center rounded-full bg-indigo-500/10 text-indigo-400 border border-indigo-500/20">
        <Lock className="h-7 w-7" />
      </div>

      <div>
        <h2 id={titleId} className="text-base font-semibold text-white">
          ShellFerry Locked
        </h2>
        <p className="text-xs text-slate-400 mt-1">
          {isBiometricOnly
            ? `No authenticator app or recovery codes are configured. Unlock with ${getBiometricName()} / Passkey.`
            : showBiometric
            ? `Unlock with ${getBiometricName()} / Passkey or enter your 6-digit authenticator code.`
            : 'Enter your 6-digit authenticator code or an 8-character backup recovery code to unlock.'}
        </p>
      </div>

      {showBiometric && (
        <div className="space-y-3 pt-1">
          <button
            type="button"
            onClick={handleBiometricUnlock}
            disabled={isBiometricLoading}
            className="w-full flex items-center justify-center gap-2 px-4 py-2.5 rounded-lg bg-emerald-600 hover:bg-emerald-500 text-white text-xs font-semibold tracking-wide cursor-pointer transition-colors shadow-sm disabled:opacity-50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-emerald-400"
          >
            <Fingerprint className="h-4 w-4" />
            <span>{isBiometricLoading ? 'Verifying...' : `Unlock with ${getBiometricName()} / Passkey`}</span>
          </button>

          {!isBiometricOnly && (
            <div className="flex items-center gap-2 text-[11px] text-slate-400 uppercase tracking-wider">
              <div className="flex-1 h-px bg-line" />
              <span>Or enter code</span>
              <div className="flex-1 h-px bg-line" />
            </div>
          )}
        </div>
      )}

      {isBiometricOnly ? (
        displayError && (
          <div
            role="alert"
            className="flex items-center gap-1.5 text-xs text-rose-300 bg-rose-950/40 p-2 rounded border border-rose-800/40 text-left"
          >
            <AlertCircle className="h-3.5 w-3.5 shrink-0 text-rose-400" />
            <span>{displayError}</span>
          </div>
        )
      ) : (
        <form onSubmit={handleUnlock} className="space-y-3 pt-1">
          <label htmlFor={inputId} className="sr-only">
            Authentication or backup recovery code
          </label>
          <input
            id={inputId}
            type="text"
            value={code}
            onChange={handleChange}
            placeholder="123456 or XXXX-XXXX"
            autoFocus
            className={`${inputCls} tracking-widest text-center text-sm font-mono py-2.5 rounded-lg`}
          />

          {displayError && (
            <div
              role="alert"
              className="flex items-center gap-1.5 text-xs text-rose-300 bg-rose-950/40 p-2 rounded border border-rose-800/40 text-left"
            >
              <AlertCircle className="h-3.5 w-3.5 shrink-0 text-rose-400" />
              <span>{displayError}</span>
            </div>
          )}

          <button
            type="submit"
            disabled={isLoading || !code.trim()}
            className={`${btnPrimaryCls} w-full py-2.5 font-semibold tracking-wide rounded-lg`}
          >
            <span>{isLoading ? 'Verifying...' : 'Unlock App'}</span>
            <ArrowRight className="h-4 w-4" />
          </button>
        </form>
      )}
    </Dialog>
  );
};
