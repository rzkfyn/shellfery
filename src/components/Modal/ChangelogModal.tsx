import React from 'react';
import { Sparkles, RefreshCw, X, ExternalLink } from 'lucide-react';
import { useUpdateStore } from '../../stores/updateStore';
import {
  calculateVersionDistance,
  parseSemver,
  isNewerVersion,
} from '../../services/updateChecker';
import { MarkdownRenderer } from '../Common/MarkdownRenderer';
import { tauriApi } from '../../services/tauri';
import { UpdateInstallButton } from '../Common/UpdateInstallButton';
import { Dialog } from '../Common/Dialog';
import { btnSecondaryCls, iconBtnCls, focusRingCls } from '../Common/ui';

function formatDate(dateStr: string): string {
  if (!dateStr) return '';
  try {
    const d = new Date(dateStr);
    if (isNaN(d.getTime())) return dateStr;
    return d.toLocaleDateString('en-US', {
      month: 'short',
      day: 'numeric',
      year: 'numeric',
      timeZone: 'UTC',
    });
  } catch {
    return dateStr;
  }
}

function isCurrentRelease(tagName: string, currentVersion: string): boolean {
  const r = parseSemver(tagName);
  const c = parseSemver(currentVersion);
  if (r && c) {
    return r[0] === c[0] && r[1] === c[1] && r[2] === c[2];
  }
  return tagName.trim().replace(/^v/i, '') === currentVersion.trim().replace(/^v/i, '');
}
const normalizeTag = (t?: string | null) => (t || '').trim().replace(/^v/i, '');

export const ChangelogModal: React.FC = () => {
  const {
    isChangelogOpen,
    closeChangelog,
    releases,
    isLoadingReleases,
    selectedReleaseTag,
    selectRelease,
    fetchReleases,
    currentVersion,
  } = useUpdateStore();

  if (!isChangelogOpen) return null;

  const openExternal = (url: string) => {
    if (!url || !/^https?:\/\//i.test(url)) return;
    try {
      if (typeof window !== 'undefined' && window.open) {
        window.open(url, '_blank', 'noopener,noreferrer');
      }
    } catch {
      // ignore
    }
  };

  const handleOpenReleaseUrl = (url: string) => {
    if (!url) return;
    try {
      const p = tauriApi.openUrl(url);
      if (p && typeof p.catch === 'function') {
        p.catch(() => {
          openExternal(url);
        });
      }
    } catch {
      openExternal(url);
    }
  };

  const normalizedSelectedTag = normalizeTag(selectedReleaseTag);
  const foundRelease = normalizedSelectedTag
    ? releases.find((r) => normalizeTag(r.tagName) === normalizedSelectedTag) || null
    : null;
  const selectedRelease = foundRelease || (releases.length > 0 ? releases[0] : null);

  const cleanCurrent = currentVersion.trim().replace(/^v/i, '');
  let badgeText = `v${cleanCurrent} · Current`;
  let badgeClass = 'bg-white/5 border-white/10 text-slate-300';

  if (!isLoadingReleases && releases.length > 0) {
    const distance = calculateVersionDistance(releases, currentVersion);
    if (distance.isLatest) {
      badgeText = `v${cleanCurrent} · Up to date ✓`;
      badgeClass = 'bg-emerald-500/10 border-emerald-500/20 text-emerald-400';
    } else {
      const unit = distance.behindCount === 1 ? 'version' : 'versions';
      badgeText = `v${cleanCurrent} · ${distance.behindCount} ${unit} behind latest v${distance.latestVersion}`;
      badgeClass = 'bg-amber-500/10 border-amber-500/20 text-amber-400';
    }
  }

  return (
    <Dialog
      isOpen={isChangelogOpen}
      onClose={closeChangelog}
      ariaLabel="Changelog"
      maxWidthClass="max-w-4xl"
      className="h-[min(80vh,calc(100vh-2rem))] bg-app border-line flex flex-col select-none"
    >
      {/* Header Section */}
      <div className="flex flex-wrap items-center justify-between gap-2 px-5 py-3.5 border-b border-line bg-surface-subtle shrink-0">
        <div className="flex items-center gap-3">
          <div className="p-2 rounded-lg bg-indigo-500/10 text-indigo-400 border border-indigo-500/20 shrink-0">
            <Sparkles size={18} />
          </div>
          <div>
            <h2 className="text-base font-semibold text-white">Changelog</h2>
            <p className="text-xs text-slate-400">Browse what&apos;s new in each release</p>
          </div>
        </div>

        <div className={`px-2.5 py-1 text-xs font-medium rounded-full border flex items-center gap-1.5 ${badgeClass}`}>
          <span>{badgeText}</span>
        </div>

        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={() => fetchReleases(true)}
            disabled={isLoadingReleases}
            aria-label="Check for updates"
            title="Check for updates"
            className={btnSecondaryCls}
          >
            <RefreshCw size={13} className={isLoadingReleases ? 'animate-spin' : ''} />
            <span className="hidden sm:inline">Check for updates</span>
          </button>
          <button
            type="button"
            onClick={closeChangelog}
            aria-label="Close changelog"
            className={iconBtnCls}
          >
            <X size={18} />
          </button>
        </div>
      </div>

      {/* Split Body */}
      <div className="flex-1 flex min-h-0 overflow-hidden">
        {/* Left Sidebar */}
        <div className="w-52 sm:w-64 border-r border-line flex flex-col bg-app shrink-0">
          {isLoadingReleases && releases.length === 0 ? (
            <div className="flex-1 flex flex-col items-center justify-center p-6 text-slate-400 gap-2 text-sm">
              <RefreshCw size={20} className="animate-spin text-indigo-400" />
              <span>Loading releases...</span>
            </div>
          ) : releases.length === 0 ? (
            <div className="flex-1 flex flex-col items-center justify-center p-6 text-slate-400 text-sm text-center">
              <span>No releases found</span>
            </div>
          ) : (
            <div className="flex-1 overflow-y-auto p-2 space-y-1">
              {releases.map((item, index) => {
                const isSelected =
                  normalizeTag(item.tagName) ===
                  normalizeTag(selectedRelease?.tagName ?? selectedReleaseTag);
                const isCurrent = isCurrentRelease(item.tagName, currentVersion);
                const isLatest = index === 0;
                const isNew = isNewerVersion(item.tagName, currentVersion) && !isCurrent;

                return (
                  <button
                    type="button"
                    key={item.id || item.tagName}
                    data-tag={item.tagName}
                    onClick={() => selectRelease(item.tagName)}
                    className={`w-full text-left p-2.5 rounded-lg border transition-colors cursor-pointer flex flex-col gap-1.5 ${focusRingCls} ${
                      isSelected
                        ? 'bg-surface border-indigo-500/50 text-white shadow-sm'
                        : 'bg-transparent border-transparent hover:bg-surface-hover text-slate-300'
                    }`}
                  >
                    <div className="flex items-center justify-between gap-1 w-full">
                      <div className="flex items-center gap-1.5 font-medium text-sm">
                        {isNew && (
                          <span className="w-1.5 h-1.5 rounded-full bg-amber-400 shrink-0" />
                        )}
                        <span className={isSelected ? 'text-white' : 'text-slate-200'}>
                          {item.tagName}
                        </span>
                      </div>

                      <div className="flex items-center gap-1 flex-wrap justify-end">
                        {isLatest && (
                          <span className="px-1.5 py-0.5 text-[11px] font-medium bg-indigo-500/20 text-indigo-300 border border-indigo-500/30 rounded">
                            Latest
                          </span>
                        )}
                        {isCurrent && (
                          <span className="px-1.5 py-0.5 text-[11px] font-medium bg-emerald-500/20 text-emerald-300 border border-emerald-500/30 rounded">
                            Current
                          </span>
                        )}
                        {isNew && (
                          <span className="px-1.5 py-0.5 text-[11px] font-medium bg-amber-500/20 text-amber-300 border border-amber-500/30 rounded">
                            New
                          </span>
                        )}
                      </div>
                    </div>

                    {item.publishedAt && (
                      <span className="text-xs text-slate-400">
                        {formatDate(item.publishedAt)}
                      </span>
                    )}
                  </button>
                );
              })}
            </div>
          )}
        </div>

        {/* Right Content Pane */}
        <div className="flex-1 flex flex-col min-w-0 overflow-hidden bg-surface-subtle/40">
          {!selectedRelease ? (
            <div className="flex-1 flex items-center justify-center p-6 text-slate-400 text-sm">
              Select a release to view notes.
            </div>
          ) : (
            <>
              <div className="flex flex-wrap items-center justify-between gap-2 px-5 py-3.5 border-b border-line bg-surface-subtle/80 shrink-0">
                <div className="space-y-0.5 min-w-0">
                  <h3 className="text-base font-semibold text-white truncate">
                    {selectedRelease.name || selectedRelease.tagName}
                  </h3>
                  {selectedRelease.publishedAt && (
                    <p className="text-xs text-slate-400">
                      Released on {formatDate(selectedRelease.publishedAt)}
                    </p>
                  )}
                </div>

                <div className="flex items-center gap-2 shrink-0">
                  {selectedRelease === releases[0] &&
                    isNewerVersion(selectedRelease.tagName, currentVersion) && (
                      <UpdateInstallButton
                        onOpenRelease={() => handleOpenReleaseUrl(selectedRelease.htmlUrl)}
                      />
                    )}
                  <button
                    type="button"
                    data-action="github"
                    onClick={() => handleOpenReleaseUrl(selectedRelease.htmlUrl)}
                    className={btnSecondaryCls}
                  >
                    <ExternalLink size={13} />
                    <span>View on GitHub</span>
                  </button>
                </div>
              </div>

              <div className="flex-1 overflow-y-auto p-5">
                {selectedRelease.body && selectedRelease.body.trim().length > 0 ? (
                  <MarkdownRenderer content={selectedRelease.body} />
                ) : (
                  <div className="text-slate-400 text-sm">
                    No release notes provided for this version.
                  </div>
                )}
              </div>
            </>
          )}
        </div>
      </div>
    </Dialog>
  );
};
