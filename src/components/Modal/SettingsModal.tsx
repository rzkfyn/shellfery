import React, { useState, useId } from 'react';
import {
  X,
  Palette,
  Type,
  Terminal,
  FolderTree,
  Shield,
  Info,
  RotateCcw,
} from 'lucide-react';
import { useSettingsStore, SettingsTab } from '../../stores/settingsStore';
import { Dialog } from '../Common/Dialog';
import { iconBtnCls, focusRingCls } from '../Common/ui';
import { Osc7SetupModal } from './Osc7SetupModal';
import { AppearanceTab } from './settings/AppearanceTab';
import { TerminalTab } from './settings/TerminalTab';
import { SftpTab } from './settings/SftpTab';
import { SecurityTab } from './settings/SecurityTab';
import { AboutTab } from './settings/AboutTab';

interface SettingsModalProps {
  onOpenVaultModal?: () => void;
  onOpenTotpModal?: () => void;
}

const TABS: { id: SettingsTab; label: string; icon: React.FC<{ className?: string }> }[] = [
  { id: 'appearance', label: 'Appearance', icon: Palette },
  { id: 'terminal', label: 'Terminal', icon: Terminal },
  { id: 'sftp', label: 'SFTP Explorer', icon: FolderTree },
  { id: 'security', label: 'Security', icon: Shield },
  { id: 'about', label: 'About', icon: Info },
];

export const SettingsModal: React.FC<SettingsModalProps> = ({
  onOpenVaultModal,
  onOpenTotpModal,
}) => {
  const { isOpen, activeTab, openSettings, closeSettings, resetSettings } = useSettingsStore();
  const [isOsc7ModalOpen, setIsOsc7ModalOpen] = useState(false);
  const titleId = useId();

  if (!isOpen) return null;

  return (
    <>
      <Dialog
        isOpen={isOpen}
        onClose={closeSettings}
        ariaLabelledBy={titleId}
        maxWidthClass="max-w-2xl"
        className="flex flex-col h-[min(560px,calc(100vh-2rem))] select-none"
      >
        {/* Top Header */}
        <div className="flex items-center justify-between px-5 py-3.5 border-b border-line bg-surface-subtle shrink-0">
          <div className="flex items-center gap-2.5">
            <div className="flex h-7 w-7 items-center justify-center rounded-lg bg-surface border border-line text-indigo-400 shrink-0">
              <Type className="h-3.5 w-3.5" />
            </div>
            <div>
              <h2 id={titleId} className="text-sm font-semibold text-white tracking-tight">
                Settings
              </h2>
              <p className="text-xs text-slate-400">
                Configure appearance, terminal fonts, and workspace preferences
              </p>
            </div>
          </div>
          <button
            type="button"
            onClick={closeSettings}
            aria-label="Close settings"
            title="Close (Esc)"
            className={iconBtnCls}
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        {/* Modal Body: Sidebar Navigation + Content Panel */}
        <div className="flex flex-1 min-h-0 overflow-hidden">
          {/* Left: Tab Navigation */}
          <nav
            aria-label="Settings sections"
            className="w-40 sm:w-44 border-r border-line bg-app p-2 space-y-0.5 shrink-0 overflow-y-auto"
          >
            {TABS.map((tab) => {
              const Icon = tab.icon;
              const isActive = activeTab === tab.id;
              return (
                <button
                  key={tab.id}
                  type="button"
                  onClick={() => openSettings(tab.id)}
                  className={`flex items-center gap-2.5 w-full px-2.5 py-1.5 rounded-md text-xs font-medium transition-colors text-left cursor-pointer ${focusRingCls} ${
                    isActive
                      ? 'bg-surface text-white font-semibold shadow-xs border border-line'
                      : 'text-slate-300 hover:text-white hover:bg-surface-subtle border border-transparent'
                  }`}
                >
                  <Icon className={`h-3.5 w-3.5 shrink-0 ${isActive ? 'text-indigo-400' : 'text-slate-400'}`} />
                  <span className="truncate">{tab.label}</span>
                </button>
              );
            })}

            <div className="pt-4 mt-4 border-t border-line px-2">
              <button
                type="button"
                onClick={resetSettings}
                className={`flex items-center gap-1.5 text-xs text-slate-400 hover:text-rose-300 transition-colors cursor-pointer rounded ${focusRingCls}`}
                title="Reset all settings to default values"
              >
                <RotateCcw className="h-3 w-3 shrink-0" />
                <span>Reset to Defaults</span>
              </button>
            </div>
          </nav>

          {/* Right: Tab Content */}
          <div className="flex-1 overflow-y-auto p-5 text-xs">
            {activeTab === 'appearance' && <AppearanceTab />}
            {activeTab === 'terminal' && <TerminalTab />}
            {activeTab === 'sftp' && (
              <SftpTab onOpenOsc7Modal={() => setIsOsc7ModalOpen(true)} />
            )}
            {activeTab === 'security' && (
              <SecurityTab
                onCloseSettings={closeSettings}
                onOpenVaultModal={onOpenVaultModal}
                onOpenTotpModal={onOpenTotpModal}
              />
            )}
            {activeTab === 'about' && <AboutTab onCloseSettings={closeSettings} />}
          </div>
        </div>
      </Dialog>
      <Osc7SetupModal isOpen={isOsc7ModalOpen} onClose={() => setIsOsc7ModalOpen(false)} />
    </>
  );
};
