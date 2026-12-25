import React from 'react';
import { ChevronDown } from 'lucide-react';
import { useSettingsStore } from '../../../stores/settingsStore';
import { ToggleRow, selectCls, focusRingCls } from '../../Common/ui';

export const TerminalTab: React.FC = () => {
  const { settings, updateSetting } = useSettingsStore();

  return (
    <div className="space-y-4">
      {/* Cursor Style */}
      <div>
        <div className="text-xs font-medium text-slate-100 mb-1">Cursor Style</div>
        <div className="grid grid-cols-3 gap-2">
          {[
            { id: 'block', label: 'Block ( █ )' },
            { id: 'underline', label: 'Underline ( _ )' },
            { id: 'bar', label: 'Bar ( │ )' },
          ].map((style) => (
            <button
              key={style.id}
              type="button"
              onClick={() => updateSetting('cursorStyle', style.id as 'block' | 'underline' | 'bar')}
              className={`py-2 px-3 rounded-md border text-center font-mono text-xs cursor-pointer transition-colors ${focusRingCls} ${
                settings.cursorStyle === style.id
                  ? 'bg-surface border-indigo-500 text-white font-semibold'
                  : 'bg-app border-line text-slate-300 hover:text-white hover:border-slate-500'
              }`}
            >
              {style.label}
            </button>
          ))}
        </div>
      </div>

      {/* Cursor Blink */}
      <ToggleRow
        label="Cursor Blinking"
        description="Animate cursor pulse in active terminal"
        checked={settings.cursorBlink}
        onChange={(checked) => updateSetting('cursorBlink', checked)}
        className="pt-3 border-t border-line"
      />

      {/* Scrollback Buffer */}
      <div className="pt-3 border-t border-line">
        <label htmlFor="settings-scrollback" className="block text-xs font-medium text-slate-100 mb-1">
          Scrollback Buffer Lines
        </label>
        <p className="text-xs text-slate-400 mb-2">
          Maximum lines of terminal history kept in memory per session.
        </p>
        <div className="relative w-48">
          <select
            id="settings-scrollback"
            value={settings.scrollback}
            onChange={(e) => updateSetting('scrollback', Number(e.target.value))}
            className={selectCls}
          >
            <option value={1000} className="bg-surface-subtle text-slate-100">1,000 lines</option>
            <option value={5000} className="bg-surface-subtle text-slate-100">5,000 lines (Default)</option>
            <option value={10000} className="bg-surface-subtle text-slate-100">10,000 lines</option>
            <option value={20000} className="bg-surface-subtle text-slate-100">20,000 lines</option>
          </select>
          <ChevronDown className="absolute right-2.5 top-1/2 -translate-y-1/2 h-3.5 w-3.5 text-slate-400 pointer-events-none" />
        </div>
      </div>

      {/* Copy on Select */}
      <ToggleRow
        label="Copy on Select"
        description="Automatically copy highlighted text to clipboard"
        checked={settings.copyOnSelect}
        onChange={(checked) => updateSetting('copyOnSelect', checked)}
        className="pt-3 border-t border-line"
      />

      {/* Confirm Close Session */}
      <ToggleRow
        label="Confirm on Close Tab"
        description="Ask confirmation before terminating active SSH session"
        checked={settings.confirmCloseSession}
        onChange={(checked) => updateSetting('confirmCloseSession', checked)}
        className="pt-3 border-t border-line"
      />
    </div>
  );
};
