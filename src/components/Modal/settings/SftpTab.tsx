import React from 'react';
import { HelpCircle } from 'lucide-react';
import { useSettingsStore } from '../../../stores/settingsStore';
import { ToggleRow, inputCls, focusRingCls } from '../../Common/ui';

interface SftpTabProps {
  onOpenOsc7Modal: () => void;
}

export const SftpTab: React.FC<SftpTabProps> = ({ onOpenOsc7Modal }) => {
  const { settings, updateSetting } = useSettingsStore();

  return (
    <div className="space-y-4">
      {/* Default View Mode */}
      <div>
        <div className="text-xs font-medium text-slate-100 mb-1">Default View Mode</div>
        <p className="text-xs text-slate-400 mb-2">
          Layout to open automatically when connecting to an SSH profile.
        </p>
        <div className="grid grid-cols-3 gap-2">
          {[
            { id: 'terminal', label: 'Terminal Only' },
            { id: 'split', label: 'Split (Terminal + SFTP)' },
            { id: 'sftp', label: 'SFTP Only' },
          ].map((mode) => (
            <button
              key={mode.id}
              type="button"
              onClick={() => updateSetting('defaultViewMode', mode.id as 'terminal' | 'split' | 'sftp')}
              className={`py-2 px-3 rounded-md border text-center text-xs font-medium cursor-pointer transition-colors ${focusRingCls} ${
                settings.defaultViewMode === mode.id
                  ? 'bg-surface border-indigo-500 text-white font-semibold'
                  : 'bg-app border-line text-slate-300 hover:text-white hover:border-slate-500'
              }`}
            >
              {mode.label}
            </button>
          ))}
        </div>
      </div>

      {/* Double-Click File Action */}
      <div className="pt-3 border-t border-line">
        <div className="text-xs font-medium text-slate-100 mb-1">Double-Click File Action</div>
        <p className="text-xs text-slate-400 mb-2">
          Action executed when double-clicking a file in file panes (directories always navigate).
        </p>
        <div className="grid grid-cols-2 gap-2">
          {[
            { id: 'transfer', label: 'Transfer to Opposite Pane' },
            { id: 'edit', label: 'Open in Built-in Editor' },
          ].map((act) => (
            <button
              key={act.id}
              type="button"
              onClick={() => updateSetting('fileDoubleClickAction', act.id as 'transfer' | 'edit')}
              className={`py-2 px-3 rounded-md border text-center text-xs font-medium cursor-pointer transition-colors ${focusRingCls} ${
                (settings.fileDoubleClickAction || 'transfer') === act.id
                  ? 'bg-surface border-indigo-500 text-white font-semibold'
                  : 'bg-app border-line text-slate-300 hover:text-white hover:border-slate-500'
              }`}
            >
              {act.label}
            </button>
          ))}
        </div>
      </div>

      {/* Default File Editor */}
      <div className="pt-3 border-t border-line">
        <div className="text-xs font-medium text-slate-100 mb-1">Default File Editor</div>
        <p className="text-xs text-slate-400 mb-2">
          Choose built-in CodeMirror editor or launch an external application.
        </p>
        <div className="grid grid-cols-3 gap-2 mb-2">
          {[
            { id: 'builtin', label: 'Built-in Editor' },
            { id: 'system', label: 'OS Default App' },
            { id: 'custom', label: 'Custom Command' },
          ].map((ed) => (
            <button
              key={ed.id}
              type="button"
              onClick={() => updateSetting('fileEditorType', ed.id as 'builtin' | 'system' | 'custom')}
              className={`py-2 px-3 rounded-md border text-center text-xs font-medium cursor-pointer transition-colors ${focusRingCls} ${
                (settings.fileEditorType || 'builtin') === ed.id
                  ? 'bg-surface border-indigo-500 text-white font-semibold'
                  : 'bg-app border-line text-slate-300 hover:text-white hover:border-slate-500'
              }`}
            >
              {ed.label}
            </button>
          ))}
        </div>
        {settings.fileEditorType === 'custom' && (
          <div className="mt-2">
            <label htmlFor="settings-custom-editor" className="sr-only">
              Custom editor command
            </label>
            <input
              id="settings-custom-editor"
              type="text"
              value={settings.customEditorCommand}
              onChange={(e) => updateSetting('customEditorCommand', e.target.value)}
              placeholder="e.g. code, notepad++, subl, /usr/bin/cursor"
              className={`${inputCls} font-mono`}
            />
          </div>
        )}
      </div>

      {/* Show Hidden Files */}
      <ToggleRow
        label="Show Hidden Files (Dotfiles)"
        description="Display files and directories starting with a dot"
        checked={settings.sftpShowHiddenFiles}
        onChange={(checked) => updateSetting('sftpShowHiddenFiles', checked)}
        className="pt-3 border-t border-line"
      />

      {/* SFTP to Terminal Navigation (Auto-CD) */}
      <ToggleRow
        label="Sync SFTP to Terminal"
        description="Send cd command to active terminal when navigating remote folders"
        checked={settings.sftpSyncToTerminal}
        onChange={(checked) => updateSetting('sftpSyncToTerminal', checked)}
        className="pt-3 border-t border-line"
      />

      {/* Terminal to SFTP Navigation (Auto-Follow) */}
      <ToggleRow
        label="Sync Terminal to SFTP"
        description="Follow terminal working directory via OSC 7 escape sequences"
        checked={settings.sftpSyncFromTerminal}
        onChange={(checked) => updateSetting('sftpSyncFromTerminal', checked)}
        className="pt-3 border-t border-line"
        labelExtra={
          <button
            type="button"
            onClick={onOpenOsc7Modal}
            aria-label="View remote shell setup guide"
            title="View remote shell setup guide"
            className={`text-slate-400 hover:text-indigo-400 transition-colors cursor-pointer rounded ${focusRingCls}`}
          >
            <HelpCircle className="h-3.5 w-3.5" />
          </button>
        }
      />
    </div>
  );
};
