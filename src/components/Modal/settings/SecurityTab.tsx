import React from 'react';
import { useSettingsStore } from '../../../stores/settingsStore';
import { useSavedConnectionStore } from '../../../stores/savedConnectionStore';
import { useTotpStore } from '../../../stores/totpStore';
import { useBiometricStore } from '../../../stores/biometricStore';
import { useBugReportStore } from '../../../stores/bugReportStore';
import { getBiometricName } from '../../../utils/platform';
import { ToggleRow, btnSecondaryCls, sectionCardCls } from '../../Common/ui';

interface SecurityTabProps {
  onCloseSettings: () => void;
  onOpenVaultModal?: () => void;
  onOpenTotpModal?: () => void;
}

export const SecurityTab: React.FC<SecurityTabProps> = ({
  onCloseSettings,
  onOpenVaultModal,
  onOpenTotpModal,
}) => {
  const { settings, updateSetting } = useSettingsStore();
  const { vaultStatus } = useSavedConnectionStore();
  const totpConfig = useTotpStore((s) => s.config);
  const { isEnabled: isBiometricEnabled, isAvailable: isBiometricAvailable } = useBiometricStore();

  return (
    <div className="space-y-4">
      <p className="text-slate-300 text-xs leading-relaxed">
        Manage app lock, hardware passkeys, and AES-256 disk encryption protecting your saved credentials.
      </p>

      <div className={sectionCardCls}>
        {/* Master Password Vault */}
        <div className="flex items-center justify-between p-3.5 gap-3">
          <div>
            <div className="flex items-center gap-2">
              <span className="font-medium text-slate-100">Master Password Vault</span>
              {vaultStatus.isEncrypted ? (
                <span className="flex items-center gap-1 text-[11px] text-emerald-400 font-medium">
                  <span className="h-1.5 w-1.5 rounded-full bg-emerald-400" />
                  {vaultStatus.isUnlocked ? 'Unlocked' : 'Locked'}
                </span>
              ) : (
                <span className="text-[11px] text-slate-400 font-mono">Unencrypted</span>
              )}
            </div>
            <p className="text-xs text-slate-400 mt-0.5">
              AES-256-GCM encryption with PBKDF2 key derivation for saved passwords
            </p>
          </div>
          {onOpenVaultModal && (
            <button
              type="button"
              onClick={() => {
                onCloseSettings();
                onOpenVaultModal();
              }}
              className={`${btnSecondaryCls} shrink-0`}
            >
              Manage Vault
            </button>
          )}
        </div>

        {/* Touch ID / Passkey */}
        <div className="flex items-center justify-between p-3.5 gap-3">
          <div>
            <div className="flex items-center gap-2">
              <span className="font-medium text-slate-100">{getBiometricName()} / Passkey</span>
              {isBiometricEnabled ? (
                <span className="flex items-center gap-1 text-[11px] text-emerald-400 font-medium">
                  <span className="h-1.5 w-1.5 rounded-full bg-emerald-400" />
                  Active
                </span>
              ) : (
                <span className="text-[11px] text-slate-400 font-mono">
                  {isBiometricAvailable ? 'Disabled' : 'Not Configured'}
                </span>
              )}
            </div>
            <p className="text-xs text-slate-400 mt-0.5">
              Hardware-backed biometric authentication
            </p>
          </div>
        </div>

        {/* 2FA App Lock */}
        <div className="flex items-center justify-between p-3.5 gap-3">
          <div>
            <div className="flex items-center gap-2">
              <span className="font-medium text-slate-100">Two-Factor Authentication</span>
              {totpConfig.enabled ? (
                <span className="flex items-center gap-1 text-[11px] text-emerald-400 font-medium">
                  <span className="h-1.5 w-1.5 rounded-full bg-emerald-400" />
                  Active
                </span>
              ) : (
                <span className="text-[11px] text-slate-400 font-mono">Disabled</span>
              )}
            </div>
            <p className="text-xs text-slate-400 mt-0.5">
              Time-based one-time password (TOTP) app lock
            </p>
          </div>
          {onOpenTotpModal && (
            <button
              type="button"
              onClick={() => {
                onCloseSettings();
                onOpenTotpModal();
              }}
              className={`${btnSecondaryCls} shrink-0`}
            >
              Configure 2FA
            </button>
          )}
        </div>

        {/* CrashPulse Reporter */}
        <ToggleRow
          label="Send anonymous crash reports"
          description="Helps improve ShellFerry stability by sending sanitized error logs to CrashPulse. No personal data or credentials are ever collected."
          checked={settings.sendCrashReports}
          onChange={(checked) => updateSetting('sendCrashReports', checked)}
          className="p-3.5"
        />

        {/* Manual Feedback / Bug Report */}
        <div className="flex items-center justify-between p-3.5 gap-3">
          <div>
            <span className="font-medium text-slate-100">Feedback & Diagnostics</span>
            <p className="text-xs text-slate-400 mt-0.5">
              Encountered a bug or want to suggest an improvement? Send a report directly.
            </p>
          </div>
          <button
            type="button"
            onClick={() => {
              onCloseSettings();
              useBugReportStore.getState().openBugReport();
            }}
            className={`${btnSecondaryCls} shrink-0`}
          >
            Report an issue or send feedback
          </button>
        </div>
      </div>
    </div>
  );
};
