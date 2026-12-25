import React, { useState, useEffect, useId } from 'react';
import { ShieldCheck, X, Copy, Check, AlertCircle, Fingerprint, KeyRound, ChevronDown } from 'lucide-react';
import QRCode from 'qrcode';
import { tauriApi } from '../../services/tauri';
import { TotpConfig, TotpSetupInfo } from '../../types';
import { useTotpStore } from '../../stores/totpStore';
import { useBiometricStore } from '../../stores/biometricStore';
import { getBiometricName } from '../../utils/platform';
import { Dialog } from '../Common/Dialog';
import {
  btnPrimaryCls,
  btnSecondaryCls,
  btnDangerCls,
  iconBtnCls,
  inputCls,
  selectCls,
  sectionCardCls,
  focusRingCls,
} from '../Common/ui';

export const IDLE_PRESETS = [0, 5, 15, 30, 60];
export const MIN_IDLE_MINS = 1;
export const MAX_IDLE_MINS = 1440;

interface TotpModalProps {
  isOpen: boolean;
  config: TotpConfig;
  onClose: () => void;
  onConfigChange: () => void;
}

export const TotpModal: React.FC<TotpModalProps> = ({
  isOpen,
  config,
  onClose,
  onConfigChange,
}) => {
  const [setupInfo, setSetupInfo] = useState<TotpSetupInfo | null>(null);
  const [qrDataUrl, setQrDataUrl] = useState<string | null>(null);
  const [verifyCode, setVerifyCode] = useState('');
  const [backupCodes, setBackupCodes] = useState<string[] | null>(null);
  const [disableCode, setDisableCode] = useState('');
  const [selectedTimeout, setSelectedTimeout] = useState<number>(config.idleTimeoutMins || 15);
  const [customMode, setCustomMode] = useState<boolean>(!IDLE_PRESETS.includes(config.idleTimeoutMins ?? 15));
  const [customValue, setCustomValue] = useState<string>(String(config.idleTimeoutMins ?? 15));
  const [copied, setCopied] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [isLoading, setIsLoading] = useState(false);
  const [biometricLoading, setBiometricLoading] = useState(false);
  const [needsRecoveryPrompt, setNeedsRecoveryPrompt] = useState(false);

  const idPrefix = useId();
  const titleId = `${idPrefix}-title`;

  const {
    isAvailable: isBiometricAvailable,
    isEnabled: isBiometricEnabled,
    checkAvailability: checkBiometricAvailability,
    setEnabled: setBiometricEnabled,
    authenticate: authenticateBiometric,
  } = useBiometricStore();

  useEffect(() => {
    if (isOpen) {
      checkBiometricAvailability();
    }
  }, [isOpen, checkBiometricAvailability]);

  const handleToggleBiometric = async () => {
    const bioName = getBiometricName();
    if (isBiometricEnabled) {
      setBiometricEnabled(false);
    } else {
      setBiometricLoading(true);
      setError(null);
      try {
        const verified = await authenticateBiometric(`Enable ${bioName} / Passkey for ShellFerry`);
        if (verified) {
          setBiometricEnabled(true);
        } else {
          setError('Biometric verification cancelled or failed.');
        }
      } catch (err: any) {
        setError(err?.message || 'Biometric verification failed.');
      } finally {
        setBiometricLoading(false);
      }
    }
  };

  useEffect(() => {
    if (!isOpen) {
      setSetupInfo(null);
      setVerifyCode('');
      setBackupCodes(null);
      setError(null);
      setDisableCode('');
      setNeedsRecoveryPrompt(false);
      return;
    }

    if (!config.enabled) {
      tauriApi.totpGenerateSecret().then((info) => {
        setSetupInfo(info);
      });
    } else {
      setSelectedTimeout(config.idleTimeoutMins ?? 15);
    }
  }, [isOpen, config.enabled, config.idleTimeoutMins]);

  useEffect(() => {
    if (setupInfo?.uri) {
      QRCode.toDataURL(setupInfo.uri, {
        margin: 1,
        width: 160,
        color: { dark: '#000000', light: '#ffffff' },
      })
        .then(setQrDataUrl)
        .catch(() => setQrDataUrl(null));
    } else {
      setQrDataUrl(null);
    }
  }, [setupInfo?.uri]);

  if (!isOpen) return null;

  const handleCopySecret = () => {
    if (!setupInfo) return;
    navigator.clipboard.writeText(setupInfo.secret);
    setCopied(true);
    setTimeout(() => setCopied(false), 2000);
  };

  const handleCopyBackupCodes = () => {
    if (!backupCodes) return;
    navigator.clipboard.writeText(backupCodes.join('\n'));
    setCopied(true);
    setTimeout(() => setCopied(false), 2000);
  };

  const handleEnableTotp = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!setupInfo || !verifyCode) return;

    setIsLoading(true);
    setError(null);
    try {
      const codes = await tauriApi.totpEnable(setupInfo.secret, verifyCode);
      setBackupCodes(codes);
      onConfigChange();
    } catch (err: any) {
      setError(err?.message || String(err));
    } finally {
      setIsLoading(false);
    }
  };

  const handleDisableTotp = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!disableCode) return;

    setIsLoading(true);
    setError(null);
    try {
      await tauriApi.totpDisable(disableCode);
      setDisableCode('');
      onConfigChange();
      if (isBiometricEnabled) {
        setNeedsRecoveryPrompt(true);
      } else {
        onClose();
      }
    } catch (err: any) {
      setError(err?.message || String(err));
    } finally {
      setIsLoading(false);
    }
  };

  const commitCustom = () => {
    const n = Math.round(Number(customValue));
    const clamped = Math.min(MAX_IDLE_MINS, Math.max(MIN_IDLE_MINS, Number.isFinite(n) ? n : 15));
    setCustomValue(String(clamped));
    handleSaveTimeout(clamped);
  };

  const handleSaveTimeout = async (mins: number) => {
    setSelectedTimeout(mins);
    try {
      await useTotpStore.getState().updateIdleTimeout(mins);
      onConfigChange();
    } catch (err) {
      console.error('Failed to update idle timeout:', err);
    }
  };

  const handleGenerateRecoveryCodes = async () => {
    setBiometricLoading(true);
    setError(null);
    try {
      const bioName = getBiometricName();
      const verified = await authenticateBiometric(
        `Verify identity with ${bioName} to generate emergency recovery codes`
      );
      if (verified) {
        const codes = await tauriApi.totpGenerateEmergencyRecoveryCodes();
        setNeedsRecoveryPrompt(false);
        setBackupCodes(codes);
        onConfigChange();
      } else {
        setError('Verification cancelled or failed. Recovery codes were not generated.');
      }
    } catch (err: any) {
      setError(err?.message || 'Failed to generate recovery codes');
    } finally {
      setBiometricLoading(false);
    }
  };

  return (
    <Dialog
      isOpen={isOpen}
      onClose={backupCodes ? undefined : onClose}
      dismissible={!backupCodes}
      ariaLabelledBy={titleId}
      maxWidthClass="max-w-md"
      className="p-5 overflow-y-auto select-none"
    >
      {/* Header */}
      <div className="flex items-center justify-between pb-3 border-b border-line">
        <div>
          <h3 id={titleId} className="text-sm font-semibold text-white">
            App Security & 2FA
          </h3>
          <p className="text-xs text-slate-400 mt-0.5">
            {config.enabled ? 'Two-factor authentication is active' : 'Secure ShellFerry with an Authenticator App'}
          </p>
        </div>
        {!backupCodes && (
          <button type="button" onClick={onClose} aria-label="Close" className={iconBtnCls}>
            <X className="h-4 w-4" />
          </button>
        )}
      </div>

      {/* Post-TOTP-disable prompt when biometric lock remains enabled without backup codes */}
      {needsRecoveryPrompt && !backupCodes ? (
        <div className="mt-4 space-y-4">
          <div
            role="alert"
            className="flex items-start gap-2 p-3 rounded-lg bg-amber-950/30 border border-amber-800/40 text-xs text-amber-200"
          >
            <AlertCircle className="h-4 w-4 shrink-0 mt-0.5 text-amber-400" />
            <div>
              <p className="font-semibold text-white">Recovery codes were cleared</p>
              <p className="text-xs text-amber-200/90 mt-1">
                2FA was disabled, so your backup recovery codes have been removed. Because {getBiometricName()} / Passkey lock is still enabled, generate new emergency recovery codes so you don&apos;t get locked out if biometrics reset.
              </p>
            </div>
          </div>

          {error && (
            <div
              role="alert"
              className="flex items-center gap-1.5 text-xs text-rose-300 bg-rose-950/40 p-2 rounded border border-rose-800/40"
            >
              <AlertCircle className="h-3.5 w-3.5 shrink-0 text-rose-400" />
              <span>{error}</span>
            </div>
          )}

          <div className="flex justify-end gap-2 pt-2">
            <button
              type="button"
              onClick={() => {
                setNeedsRecoveryPrompt(false);
                onClose();
              }}
              className={btnSecondaryCls}
            >
              Close
            </button>
            <button
              type="button"
              onClick={handleGenerateRecoveryCodes}
              disabled={biometricLoading}
              className={btnPrimaryCls}
            >
              <KeyRound className="h-3.5 w-3.5" />
              <span>{biometricLoading ? 'Verifying...' : 'Generate Recovery Codes'}</span>
            </button>
          </div>
        </div>
      ) : config.enabled && !backupCodes ? (
        <div className="mt-4 space-y-4">
          <div className={sectionCardCls}>
            {isBiometricAvailable && (
              <div className="flex items-center justify-between p-3.5 gap-3">
                <div className="flex items-center gap-3 min-w-0">
                  <Fingerprint className="h-4 w-4 text-slate-400 shrink-0" />
                  <div className="min-w-0">
                    <div className="flex items-center gap-2 flex-wrap">
                      <span className="text-xs font-medium text-slate-100">
                        {getBiometricName()} / Passkey
                      </span>
                      {isBiometricEnabled && (
                        <span className="flex items-center gap-1 text-[11px] text-emerald-400 font-medium">
                          <span className="h-1.5 w-1.5 rounded-full bg-emerald-400" />
                          Active
                        </span>
                      )}
                    </div>
                    <p className="text-xs text-slate-400 mt-0.5">
                      Unlock using biometric authentication alongside 2FA
                    </p>
                  </div>
                </div>
                <button
                  type="button"
                  onClick={handleToggleBiometric}
                  disabled={biometricLoading}
                  className={isBiometricEnabled ? `${btnSecondaryCls} shrink-0` : `${btnPrimaryCls} shrink-0`}
                >
                  {biometricLoading ? 'Verifying...' : isBiometricEnabled ? 'Disable' : 'Enable'}
                </button>
              </div>
            )}

            {isBiometricEnabled && (
              <div className="p-3.5 space-y-2.5">
                <div className="flex items-center justify-between gap-2">
                  <div className="flex items-center gap-3 min-w-0">
                    <KeyRound className="h-4 w-4 text-slate-400 shrink-0" />
                    <div>
                      <span className="text-xs font-medium text-slate-100">
                        Emergency Recovery Kit
                      </span>
                      <p className="text-xs text-slate-400 mt-0.5">
                        Backup codes in case biometrics or device reset
                      </p>
                    </div>
                  </div>
                  <span className="text-[11px] font-mono shrink-0">
                    {config.hasBackupCodes ? (
                      <span className="text-emerald-400 font-medium flex items-center gap-1">
                        <span className="h-1.5 w-1.5 rounded-full bg-emerald-400" />
                        Configured
                      </span>
                    ) : (
                      <span className="text-amber-400 font-medium flex items-center gap-1">
                        <span className="h-1.5 w-1.5 rounded-full bg-amber-400" />
                        Missing
                      </span>
                    )}
                  </span>
                </div>
                <button
                  type="button"
                  onClick={handleGenerateRecoveryCodes}
                  disabled={biometricLoading}
                  className={`${btnSecondaryCls} w-full`}
                >
                  <ShieldCheck className="h-3.5 w-3.5 text-slate-400" />
                  <span>
                    {biometricLoading
                      ? `Verifying with ${getBiometricName()}...`
                      : config.hasBackupCodes
                      ? 'Regenerate Emergency Codes'
                      : 'Generate Emergency Codes'}
                  </span>
                </button>
              </div>
            )}

            <div className="flex items-center justify-between p-3.5 gap-4">
              <div>
                <label htmlFor={`${idPrefix}-timeout`} className="text-xs font-medium text-slate-100">
                  Auto-Lock on Idle
                </label>
                <p className="text-xs text-slate-400 mt-0.5">Lock workspace after inactivity</p>
              </div>
              <div className="relative w-44 shrink-0">
                <select
                  id={`${idPrefix}-timeout`}
                  value={customMode ? 'custom' : selectedTimeout}
                  onChange={(e) => {
                    if (e.target.value === 'custom') {
                      setCustomMode(true);
                      setCustomValue(String(selectedTimeout > 0 ? selectedTimeout : 15));
                    } else {
                      setCustomMode(false);
                      handleSaveTimeout(Number(e.target.value));
                    }
                  }}
                  className={selectCls}
                >
                  <option value={5} className="bg-surface-subtle text-slate-100">5 Minutes</option>
                  <option value={15} className="bg-surface-subtle text-slate-100">15 Minutes (Default)</option>
                  <option value={30} className="bg-surface-subtle text-slate-100">30 Minutes</option>
                  <option value={60} className="bg-surface-subtle text-slate-100">1 Hour</option>
                  <option value={0} className="bg-surface-subtle text-slate-100">Disabled (Manual only)</option>
                  <option value="custom" className="bg-surface-subtle text-slate-100">Custom…</option>
                </select>
                <ChevronDown className="absolute right-2.5 top-2.5 h-3.5 w-3.5 text-slate-400 pointer-events-none" />
                {customMode && (
                  <div className="flex items-center gap-2 mt-2">
                    <input
                      type="number"
                      aria-label="Custom idle timeout in minutes"
                      min={MIN_IDLE_MINS}
                      max={MAX_IDLE_MINS}
                      value={customValue}
                      onChange={(e) => setCustomValue(e.target.value)}
                      onBlur={commitCustom}
                      onKeyDown={(e) => {
                        if (e.key === 'Enter') commitCustom();
                      }}
                      className={`${inputCls} w-20 px-2`}
                    />
                    <span className="text-[11px] text-slate-400">min (1–1440)</span>
                  </div>
                )}
              </div>
            </div>
          </div>

          {/* Disable 2FA Section */}
          <form onSubmit={handleDisableTotp} className="pt-3 border-t border-line space-y-2">
            <label htmlFor={`${idPrefix}-disable-code`} className="block text-xs font-medium text-slate-300">
              Disable Two-Factor Authentication
            </label>
            <div className="flex gap-2">
              <input
                id={`${idPrefix}-disable-code`}
                type="text"
                value={disableCode}
                onChange={(e) => setDisableCode(e.target.value)}
                placeholder="Enter 6-digit code or backup code"
                className={`${inputCls} flex-1 focus:border-rose-500`}
              />
              <button type="submit" disabled={isLoading || !disableCode} className={btnDangerCls}>
                {isLoading ? 'Checking...' : 'Disable 2FA'}
              </button>
            </div>
            {error && (
              <div
                role="alert"
                className="flex items-center gap-1.5 text-xs text-rose-300 bg-rose-950/40 p-2 rounded-md border border-rose-800/40"
              >
                <AlertCircle className="h-3.5 w-3.5 shrink-0 text-rose-400" />
                <span>{error}</span>
              </div>
            )}
          </form>
        </div>
      ) : backupCodes ? (
        <div className="mt-4 space-y-3">
          <div className="flex items-center gap-2 text-xs text-emerald-400 font-semibold">
            <Check className="h-4 w-4" />
            <span>2FA Activated Successfully!</span>
          </div>
          <p className="text-xs text-slate-300">
            Save these one-time recovery backup codes in a safe place. You can use them to unlock ShellFerry if you lose your phone:
          </p>

          <div className="grid grid-cols-2 gap-2 p-3 rounded bg-app border border-line font-mono text-xs text-slate-200">
            {backupCodes.map((c, i) => (
              <div key={i} className="text-center py-1 bg-surface-subtle rounded border border-line">
                {c}
              </div>
            ))}
          </div>

          <div className="flex justify-between items-center pt-2">
            <button type="button" onClick={handleCopyBackupCodes} className={btnSecondaryCls}>
              {copied ? <Check className="h-3.5 w-3.5 text-emerald-400" /> : <Copy className="h-3.5 w-3.5" />}
              <span>{copied ? 'Copied!' : 'Copy All Codes'}</span>
            </button>
            <button type="button" onClick={onClose} className={btnPrimaryCls}>
              Done
            </button>
          </div>
        </div>
      ) : (
        <form onSubmit={handleEnableTotp} className="mt-4 space-y-3">
          <p className="text-xs text-slate-300">
            Scan barcode or enter key in your authenticator app (Google Authenticator, Aegis, 1Password, etc.):
          </p>

          {qrDataUrl && (
            <div className="flex flex-col items-center justify-center p-3 rounded bg-app border border-line">
              <img
                src={qrDataUrl}
                alt="2FA QR Code"
                className="h-36 w-36 rounded bg-white p-1.5 shadow-md"
              />
              <span className="text-xs text-slate-400 mt-1.5">
                Scan with Authenticator app camera
              </span>
            </div>
          )}

          {setupInfo && (
            <div className="p-3 rounded bg-app border border-line space-y-2">
              <div className="flex items-center justify-between text-xs text-slate-400">
                <span>Secret Key:</span>
                <button
                  type="button"
                  onClick={handleCopySecret}
                  className={`flex items-center gap-1 text-indigo-400 hover:text-indigo-300 cursor-pointer rounded ${focusRingCls}`}
                >
                  {copied ? <Check className="h-3 w-3 text-emerald-400" /> : <Copy className="h-3 w-3" />}
                  <span>{copied ? 'Copied' : 'Copy'}</span>
                </button>
              </div>
              <div className="font-mono text-xs text-slate-100 font-semibold tracking-wider select-all break-all">
                {setupInfo.secret}
              </div>
            </div>
          )}

          <div>
            <label htmlFor={`${idPrefix}-verify-code`} className="block text-xs font-medium text-slate-300 mb-1">
              Enter 6-digit code from app to verify:
            </label>
            <input
              id={`${idPrefix}-verify-code`}
              type="text"
              maxLength={6}
              value={verifyCode}
              onChange={(e) => setVerifyCode(e.target.value.replace(/\D/g, ''))}
              placeholder="123456"
              autoFocus
              className={`${inputCls} tracking-widest text-center text-sm font-mono py-2`}
            />
          </div>

          {error && (
            <div
              role="alert"
              className="flex items-center gap-1.5 text-xs text-rose-300 bg-rose-950/40 p-2 rounded border border-rose-800/40"
            >
              <AlertCircle className="h-3.5 w-3.5 shrink-0 text-rose-400" />
              <span>{error}</span>
            </div>
          )}

          <div className="flex justify-end gap-2 pt-2">
            <button type="button" onClick={onClose} className={btnSecondaryCls}>
              Cancel
            </button>
            <button
              type="submit"
              disabled={isLoading || verifyCode.length !== 6}
              className={btnPrimaryCls}
            >
              {isLoading ? 'Verifying...' : 'Activate 2FA'}
            </button>
          </div>
        </form>
      )}
    </Dialog>
  );
};
