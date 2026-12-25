import React, { useState, useEffect, useRef } from 'react';
import { Terminal, Copy, Check, X, ExternalLink } from 'lucide-react';
import { tauriApi } from '../../services/tauri';
import { Dialog } from '../Common/Dialog';
import { btnPrimaryCls, iconBtnCls, focusRingCls } from '../Common/ui';

const OSC7_SPECS_URL = 'https://iterm2.com/documentation-escape-codes.html';
export type ShellType = 'bash' | 'zsh' | 'fish';

export interface ShellConfig {
  name: string;
  configPath: string;
  instruction: string;
  snippet: string;
}

export const SHELL_CONFIGS: Record<ShellType, ShellConfig> = {
  bash: {
    name: 'Bash',
    configPath: '~/.bashrc',
    instruction: 'Add to ~/.bashrc on the remote server, then run source ~/.bashrc.',
    snippet: `osc7_cwd() {
  printf "\\033]7;file://%s%s\\033\\\\" "$HOSTNAME" "$PWD"
}
PROMPT_COMMAND="osc7_cwd; $PROMPT_COMMAND"`,
  },
  zsh: {
    name: 'Zsh',
    configPath: '~/.zshrc',
    instruction: 'Add to ~/.zshrc on the remote server, then run source ~/.zshrc.',
    snippet: `chpwd_osc7() {
  print -n "\\e]7;file://\${HOST}\${PWD}\\a"
}
autoload -Uz add-zsh-hook
add-zsh-hook chpwd chpwd_osc7`,
  },
  fish: {
    name: 'Fish',
    configPath: '~/.config/fish/config.fish',
    instruction: 'Add to ~/.config/fish/config.fish on the remote server.',
    snippet: `function emit_osc7 --on-variable PWD
  printf '\\e]7;file://%s%s\\e\\\\' (hostname) $PWD
end`,
  },
};

export interface Osc7SetupModalProps {
  isOpen: boolean;
  onClose: () => void;
  defaultTab?: ShellType;
}

const SHELL_TABS: ShellType[] = ['bash', 'zsh', 'fish'];

export const Osc7SetupModal: React.FC<Osc7SetupModalProps> = ({
  isOpen,
  onClose,
  defaultTab = 'bash',
}) => {
  const [activeTab, setActiveTab] = useState<ShellType>(defaultTab);
  const [copied, setCopied] = useState(false);
  const copyTimeoutRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const titleId = 'osc7-modal-title';

  useEffect(() => {
    setActiveTab(defaultTab);
    setCopied(false);
  }, [isOpen, defaultTab]);

  useEffect(() => {
    return () => {
      if (copyTimeoutRef.current) {
        clearTimeout(copyTimeoutRef.current);
      }
    };
  }, []);

  if (!isOpen) return null;

  const handleTabChange = (tab: ShellType) => {
    setActiveTab(tab);
    setCopied(false);
  };

  const handleCopy = async () => {
    try {
      await navigator.clipboard.writeText(SHELL_CONFIGS[activeTab].snippet);
      setCopied(true);
      if (copyTimeoutRef.current) clearTimeout(copyTimeoutRef.current);
      copyTimeoutRef.current = setTimeout(() => {
        setCopied(false);
      }, 2000);
    } catch {
      // Ignore clipboard failure
    }
  };

  return (
    <Dialog
      isOpen={isOpen}
      onClose={onClose}
      ariaLabelledBy={titleId}
      maxWidthClass="max-w-lg"
      className="flex flex-col select-none"
    >
      {/* Header */}
      <div className="flex items-center justify-between px-5 py-3.5 border-b border-line bg-surface-subtle">
        <div className="flex items-center gap-2.5">
          <div className="flex h-7 w-7 items-center justify-center rounded-lg bg-surface border border-line text-indigo-400 shrink-0">
            <Terminal className="h-3.5 w-3.5" />
          </div>
          <h2 id={titleId} className="text-sm font-semibold text-white tracking-tight">
            Remote Shell OSC 7 Setup
          </h2>
        </div>
        <button
          type="button"
          onClick={onClose}
          aria-label="Close"
          title="Close (Esc)"
          className={iconBtnCls}
        >
          <X className="h-4 w-4" />
        </button>
      </div>

      {/* Modal Body */}
      <div className="p-5 space-y-4 overflow-y-auto">
        <p className="text-xs text-slate-300 leading-relaxed">
          SSH connections require remote shells to emit OSC 7 escape sequences to notify ShellFerry of directory changes. Add the configuration snippet below to your remote shell profile.
        </p>

        {/* Shell Selector Tabs */}
        <div className="flex items-center gap-1.5 p-1 rounded-lg bg-app border border-line">
          {SHELL_TABS.map((tabKey) => {
            const tab = SHELL_CONFIGS[tabKey];
            const isActive = activeTab === tabKey;
            return (
              <button
                key={tabKey}
                type="button"
                onClick={() => handleTabChange(tabKey)}
                className={`flex-1 px-3 py-1.5 text-xs font-medium rounded-md transition-colors text-center cursor-pointer ${focusRingCls} ${
                  isActive
                    ? 'bg-indigo-600/20 text-indigo-300 border border-indigo-500/30 font-semibold shadow-xs'
                    : 'text-slate-300 hover:text-white hover:bg-surface-subtle border border-transparent'
                }`}
              >
                {tab.name}
              </button>
            );
          })}
        </div>

        {/* Shell Content Block */}
        <div className="space-y-2">
          <p className="text-xs text-slate-400">
            {SHELL_CONFIGS[activeTab].instruction}
          </p>
          <pre className="p-3.5 rounded-lg bg-app border border-line font-mono text-xs text-slate-200 overflow-x-auto whitespace-pre leading-relaxed select-text">
            <code>{SHELL_CONFIGS[activeTab].snippet}</code>
          </pre>
        </div>

        {/* Action Row */}
        <div className="flex items-center justify-between pt-1">
          <button type="button" onClick={handleCopy} className={btnPrimaryCls}>
            {copied ? (
              <>
                <Check className="h-3.5 w-3.5 text-emerald-300" />
                <span>Copied!</span>
              </>
            ) : (
              <>
                <Copy className="h-3.5 w-3.5" />
                <span>Copy Snippet</span>
              </>
            )}
          </button>

          <button
            type="button"
            onClick={() => {
              tauriApi.openUrl(OSC7_SPECS_URL).catch(() => {
                window.open(OSC7_SPECS_URL, '_blank', 'noopener,noreferrer');
              });
            }}
            className={`flex items-center gap-1 text-xs text-slate-400 hover:text-indigo-400 transition-colors cursor-pointer rounded ${focusRingCls}`}
          >
            <span>OSC 7 Specs</span>
            <ExternalLink className="h-3 w-3" />
          </button>
        </div>
      </div>
    </Dialog>
  );
};
