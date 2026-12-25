import React from 'react';
import { ExternalLink } from 'lucide-react';
import { useUpdateStore } from '../../../stores/updateStore';
import { useBugReportStore } from '../../../stores/bugReportStore';
import { APP_VERSION } from '../../../version';
import { tauriApi } from '../../../services/tauri';
import { btnSecondaryCls, sectionCardCls, focusRingCls } from '../../Common/ui';

const REPO_URL = 'https://github.com/rzkfyn/openterm';

interface AboutTabProps {
  onCloseSettings: () => void;
}

export const AboutTab: React.FC<AboutTabProps> = ({ onCloseSettings }) => {
  const { isChecking, checkForUpdates, currentVersion, openChangelog } = useUpdateStore();

  const handleOpenUrl = (url: string) => {
    tauriApi.openUrl(url).catch(() => {
      window.open(url, '_blank');
    });
  };

  return (
    <div className="space-y-4">
      <div className="flex items-center gap-3.5 p-4 rounded-lg bg-app border border-line">
        <div className="flex h-12 w-12 items-center justify-center rounded-xl bg-surface border border-line p-2 shrink-0">
          <img src="/app-icon.png" alt="ShellFerry" className="h-full w-full object-contain" />
        </div>
        <div>
          <div className="flex items-center gap-2">
            <h3 className="text-base font-semibold text-white">ShellFerry</h3>
            <span className="text-[11px] font-mono px-1.5 py-0.5 rounded bg-surface text-slate-300 border border-line">
              v{currentVersion || APP_VERSION}
            </span>
          </div>
          <p className="text-xs text-slate-400 mt-0.5">
            Lightweight, Secure Dual SSH & SFTP Client for Modern Developers
          </p>
        </div>
      </div>

      <div className={sectionCardCls}>
        <div className="flex items-center justify-between p-3.5 gap-3">
          <div>
            <span className="font-medium text-slate-100">Software Updates</span>
            <p className="text-xs text-slate-400 mt-0.5">
              Check for new releases. Updates install from the status bar.
            </p>
          </div>
          <button
            type="button"
            onClick={() => checkForUpdates(true)}
            disabled={isChecking}
            className={`${btnSecondaryCls} shrink-0`}
          >
            {isChecking ? 'Checking...' : 'Check for Updates'}
          </button>
        </div>

        <div className="flex items-center justify-between p-3.5 gap-3">
          <div>
            <span className="font-medium text-slate-100">Release Notes</span>
            <p className="text-xs text-slate-400 mt-0.5">View changelog and release history</p>
          </div>
          <button
            type="button"
            onClick={() => openChangelog()}
            className={`text-xs text-indigo-300 hover:text-indigo-200 cursor-pointer rounded shrink-0 ${focusRingCls}`}
          >
            View Changelog
          </button>
        </div>

        <div className="flex items-center justify-between p-3.5 gap-3">
          <div>
            <span className="font-medium text-slate-100">Feedback & Bug Reporting</span>
            <p className="text-xs text-slate-400 mt-0.5">
              Report bugs, UI glitches, or suggest feature ideas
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

        <div className="flex items-center justify-between p-3.5 gap-3">
          <div>
            <span className="font-medium text-slate-100">GitHub Repository</span>
            <p className="text-xs text-slate-400 mt-0.5">Open source project repository</p>
          </div>
          <button
            type="button"
            onClick={() => handleOpenUrl(REPO_URL)}
            className={`flex items-center gap-1 text-xs text-indigo-300 hover:text-indigo-200 cursor-pointer rounded shrink-0 ${focusRingCls}`}
          >
            <span>rzkfyn/openterm</span>
            <ExternalLink className="h-3 w-3" />
          </button>
        </div>
      </div>
    </div>
  );
};
