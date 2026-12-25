import React, { useState } from 'react';
import { ChevronDown, Minus, Plus } from 'lucide-react';
import { useSettingsStore, FONT_PRESETS, APP_FONT_PRESETS } from '../../../stores/settingsStore';
import { useThemeStore, THEME_PRESETS } from '../../../stores/themeStore';
import { inputCls, selectCls, focusRingCls } from '../../Common/ui';

export const AppearanceTab: React.FC = () => {
  const { settings, updateSetting } = useSettingsStore();
  const { currentThemeId, setTheme } = useThemeStore();

  const [isCustomFont, setIsCustomFont] = useState(
    () => !FONT_PRESETS.some((p) => p.value === settings.fontFamily)
  );
  const [customFontInput, setCustomFontInput] = useState(settings.fontFamily);

  const [isCustomAppFont, setIsCustomAppFont] = useState(
    () => !APP_FONT_PRESETS.some((p) => p.value === settings.appFontFamily)
  );
  const [customAppFontInput, setCustomAppFontInput] = useState(settings.appFontFamily);

  return (
    <div className="space-y-4">
      {/* Theme Selector */}
      <div>
        <div className="text-xs font-medium text-slate-100 mb-1">
          Application & Terminal Theme
        </div>
        <p className="text-xs text-slate-400 mb-2">
          Applies full color palette across the application chrome and terminal session.
        </p>
        <div className="grid grid-cols-2 sm:grid-cols-3 gap-2">
          {THEME_PRESETS.map((preset) => {
            const isSelected = currentThemeId === preset.id;
            return (
              <button
                key={preset.id}
                type="button"
                onClick={() => setTheme(preset.id)}
                className={`flex items-center justify-between p-2.5 rounded-lg border text-left cursor-pointer transition-colors ${focusRingCls} ${
                  isSelected
                    ? 'bg-surface border-indigo-500 text-white shadow-xs'
                    : 'bg-app border-line text-slate-300 hover:text-white hover:border-slate-500'
                }`}
              >
                <div className="min-w-0 pr-2">
                  <p className="font-medium text-xs truncate">{preset.name}</p>
                  <p className="text-[11px] text-slate-400 font-mono mt-0.5">
                    {preset.xterm.background}
                  </p>
                </div>
                <div className="flex gap-1 shrink-0">
                  <span
                    className="h-3 w-3 rounded-full border border-white/10"
                    style={{ backgroundColor: preset.xterm.background }}
                  />
                  <span
                    className="h-3 w-3 rounded-full border border-white/10"
                    style={{ backgroundColor: preset.xterm.blue }}
                  />
                </div>
              </button>
            );
          })}
        </div>
      </div>

      {/* Font Family */}
      <div className="pt-3 border-t border-line">
        <div className="flex items-center justify-between mb-1">
          <label htmlFor="settings-terminal-font" className="text-xs font-medium text-slate-100">
            Terminal Font Family
          </label>
          <button
            type="button"
            onClick={() => setIsCustomFont(!isCustomFont)}
            className={`text-xs text-indigo-300 hover:text-indigo-200 cursor-pointer rounded ${focusRingCls}`}
          >
            {isCustomFont ? 'Choose from Presets' : 'Enter Custom Font'}
          </button>
        </div>
        <p className="text-xs text-slate-400 mb-2">
          Select a monospace typeface installed on your system.
        </p>

        {isCustomFont ? (
          <input
            id="settings-terminal-font"
            type="text"
            value={customFontInput}
            onChange={(e) => {
              setCustomFontInput(e.target.value);
              updateSetting('fontFamily', e.target.value);
            }}
            placeholder="e.g. 'JetBrains Mono', 'Fira Code', monospace"
            className={`${inputCls} font-mono`}
          />
        ) : (
          <div className="relative">
            <select
              id="settings-terminal-font"
              value={settings.fontFamily}
              onChange={(e) => {
                updateSetting('fontFamily', e.target.value);
                setCustomFontInput(e.target.value);
              }}
              className={selectCls}
            >
              {FONT_PRESETS.map((preset) => (
                <option key={preset.id} value={preset.value} className="bg-surface-subtle text-slate-100">
                  {preset.name}
                </option>
              ))}
            </select>
            <ChevronDown className="absolute right-2.5 top-1/2 -translate-y-1/2 h-3.5 w-3.5 text-slate-400 pointer-events-none" />
          </div>
        )}
      </div>

      {/* Font Size & Line Height */}
      <div className="grid grid-cols-1 sm:grid-cols-2 gap-4 pt-3 border-t border-line">
        <div>
          <div className="flex items-center justify-between mb-1">
            <label htmlFor="settings-font-size" className="text-xs font-medium text-slate-100">
              Font Size ({settings.fontSize}px)
            </label>
            <span className="text-[11px] text-slate-400 font-mono" title="Zoom in/out with keyboard in terminal">
              Cmd/Ctrl + / -
            </span>
          </div>
          <div className="flex items-center gap-1.5">
            <button
              type="button"
              aria-label="Decrease font size"
              onClick={() => updateSetting('fontSize', Math.max(10, settings.fontSize - 1))}
              disabled={settings.fontSize <= 10}
              className={`flex h-7 w-7 items-center justify-center rounded-md bg-app border border-line text-slate-200 hover:text-white hover:border-slate-500 disabled:opacity-30 cursor-pointer transition-colors ${focusRingCls}`}
              title="Decrease font size"
            >
              <Minus className="h-3.5 w-3.5" />
            </button>
            <input
              id="settings-font-size"
              type="range"
              min={10}
              max={24}
              step={1}
              value={settings.fontSize}
              onChange={(e) => updateSetting('fontSize', Number(e.target.value))}
              className="flex-1 accent-indigo-500 cursor-pointer h-1.5 bg-app rounded-lg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-indigo-500/80"
            />
            <button
              type="button"
              aria-label="Increase font size"
              onClick={() => updateSetting('fontSize', Math.min(24, settings.fontSize + 1))}
              disabled={settings.fontSize >= 24}
              className={`flex h-7 w-7 items-center justify-center rounded-md bg-app border border-line text-slate-200 hover:text-white hover:border-slate-500 disabled:opacity-30 cursor-pointer transition-colors ${focusRingCls}`}
              title="Increase font size"
            >
              <Plus className="h-3.5 w-3.5" />
            </button>
          </div>
        </div>

        <div>
          <label htmlFor="settings-line-height" className="block text-xs font-medium text-slate-100 mb-1">
            Line Height
          </label>
          <div className="relative">
            <select
              id="settings-line-height"
              value={settings.lineHeight}
              onChange={(e) => updateSetting('lineHeight', Number(e.target.value))}
              className={selectCls}
            >
              <option value={1.0} className="bg-surface-subtle text-slate-100">1.0 (Dense)</option>
              <option value={1.15} className="bg-surface-subtle text-slate-100">1.15 (Compact)</option>
              <option value={1.25} className="bg-surface-subtle text-slate-100">1.25 (Default)</option>
              <option value={1.4} className="bg-surface-subtle text-slate-100">1.4 (Spacious)</option>
            </select>
            <ChevronDown className="absolute right-2.5 top-1/2 -translate-y-1/2 h-3.5 w-3.5 text-slate-400 pointer-events-none" />
          </div>
        </div>
      </div>

      {/* Live Terminal Preview */}
      <div className="pt-3 border-t border-line">
        <div className="text-xs font-medium text-slate-300 mb-1.5">
          Live Terminal Font Preview
        </div>
        <div
          className="p-3 rounded-lg bg-app border border-line font-mono select-none overflow-hidden"
          style={{
            fontFamily: settings.fontFamily,
            fontSize: `${settings.fontSize}px`,
            lineHeight: settings.lineHeight,
          }}
        >
          <div className="text-emerald-400">user@shellferry:~$ git status</div>
          <div className="text-slate-200 mt-1">On branch main (up to date with origin/main)</div>
          <div className="text-slate-400">SSH2 / AES-256 / Dual SFTP ready.</div>
        </div>
      </div>

      {/* Application UI Typography */}
      <div className="pt-3 border-t border-line">
        <div className="flex items-center justify-between mb-1">
          <label htmlFor="settings-app-font" className="text-xs font-medium text-slate-100">
            Application Interface Font
          </label>
          <button
            type="button"
            onClick={() => setIsCustomAppFont(!isCustomAppFont)}
            className={`text-xs text-indigo-300 hover:text-indigo-200 cursor-pointer rounded ${focusRingCls}`}
          >
            {isCustomAppFont ? 'Choose from Presets' : 'Enter Custom Font'}
          </button>
        </div>
        <p className="text-xs text-slate-400 mb-2">
          Controls typography across the navigation, sidebar, dashboard, explorer, and modal interfaces.
        </p>

        {isCustomAppFont ? (
          <input
            id="settings-app-font"
            type="text"
            value={customAppFontInput}
            onChange={(e) => {
              setCustomAppFontInput(e.target.value);
              updateSetting('appFontFamily', e.target.value);
            }}
            placeholder="e.g. 'Geist', 'Inter', sans-serif"
            className={inputCls}
          />
        ) : (
          <div className="relative">
            <select
              id="settings-app-font"
              value={settings.appFontFamily}
              onChange={(e) => {
                updateSetting('appFontFamily', e.target.value);
                setCustomAppFontInput(e.target.value);
              }}
              className={selectCls}
            >
              {APP_FONT_PRESETS.map((preset) => (
                <option key={preset.id} value={preset.value} className="bg-surface-subtle text-slate-100">
                  {preset.name}
                </option>
              ))}
            </select>
            <ChevronDown className="absolute right-2.5 top-1/2 -translate-y-1/2 h-3.5 w-3.5 text-slate-400 pointer-events-none" />
          </div>
        )}
      </div>
    </div>
  );
};
