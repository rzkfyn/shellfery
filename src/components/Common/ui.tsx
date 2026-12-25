import React, { useId } from 'react';

/** Shared focus-visible ring for interactive controls. */
export const focusRingCls =
  'focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-indigo-500/80 focus-visible:ring-offset-1 focus-visible:ring-offset-app';

/** Standard text/password/number input style using theme tokens. */
export const inputCls =
  'w-full rounded-md bg-app border border-line focus:border-indigo-500 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-indigo-500/50 px-3 py-1.5 text-xs text-slate-100 placeholder-slate-400 transition-colors select-text disabled:opacity-50 disabled:cursor-not-allowed';

/** Standard select input style using theme tokens. */
export const selectCls =
  'w-full rounded-md bg-app border border-line focus:border-indigo-500 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-indigo-500/50 pl-3 pr-8 py-1.5 text-xs text-slate-100 transition-colors appearance-none cursor-pointer disabled:opacity-50';

/** Primary action button (indigo accent). */
export const btnPrimaryCls =
  'inline-flex items-center justify-center gap-1.5 px-3.5 py-1.5 rounded-md bg-indigo-600 hover:bg-indigo-500 text-xs font-medium text-white shadow-xs transition-colors cursor-pointer disabled:opacity-50 disabled:cursor-not-allowed focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-indigo-400 focus-visible:ring-offset-1 focus-visible:ring-offset-surface-subtle';

/** Secondary action button (bordered neutral surface). */
export const btnSecondaryCls =
  'inline-flex items-center justify-center gap-1.5 px-3 py-1.5 rounded-md bg-surface border border-line hover:bg-surface-hover hover:border-slate-500 text-xs font-medium text-slate-200 transition-colors cursor-pointer disabled:opacity-50 disabled:cursor-not-allowed focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-indigo-500/80';

/** Destructive action button (rose). */
export const btnDangerCls =
  'inline-flex items-center justify-center gap-1.5 px-3.5 py-1.5 rounded-md bg-rose-600 hover:bg-rose-500 text-xs font-medium text-white transition-colors cursor-pointer disabled:opacity-50 disabled:cursor-not-allowed focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-rose-400';

/** Ghost/cancel button. */
export const btnGhostCls =
  'inline-flex items-center justify-center gap-1.5 px-3 py-1.5 rounded-md text-xs font-medium text-slate-300 hover:text-white hover:bg-surface-hover transition-colors cursor-pointer disabled:opacity-50 disabled:cursor-not-allowed focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-indigo-500/80';

/** Icon-only button (always pair with aria-label). */
export const iconBtnCls =
  'inline-flex items-center justify-center rounded-md p-1.5 text-slate-300 hover:text-white hover:bg-surface-hover transition-colors cursor-pointer disabled:opacity-40 disabled:cursor-not-allowed focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-indigo-500/80';

/** Grouped settings/list card container. */
export const sectionCardCls =
  'rounded-lg bg-app border border-line divide-y divide-line overflow-hidden';

interface ToggleRowProps {
  label: string;
  description?: string;
  checked: boolean;
  onChange: (checked: boolean) => void;
  labelExtra?: React.ReactNode;
  id?: string;
  disabled?: boolean;
  className?: string;
}

/** Accessible toggle switch row used across Settings sections. */
export const ToggleRow: React.FC<ToggleRowProps> = ({
  label,
  description,
  checked,
  onChange,
  labelExtra,
  id,
  disabled = false,
  className = '',
}) => {
  const autoId = useId();
  const inputId = id || autoId;

  return (
    <div className={`flex items-center justify-between gap-4 ${className}`}>
      <div className="min-w-0">
        <div className="flex items-center gap-1.5">
          <label htmlFor={inputId} className="text-xs font-medium text-slate-100 cursor-pointer">
            {label}
          </label>
          {labelExtra}
        </div>
        {description && (
          <p className="text-xs text-slate-400 mt-0.5 leading-relaxed">{description}</p>
        )}
      </div>
      <label className="relative inline-flex items-center cursor-pointer shrink-0">
        <input
          id={inputId}
          type="checkbox"
          checked={checked}
          disabled={disabled}
          onChange={(e) => onChange(e.target.checked)}
          className="sr-only peer"
        />
        <span className="w-9 h-5 bg-app border border-line rounded-full transition-colors peer-focus-visible:ring-2 peer-focus-visible:ring-indigo-400 peer-focus-visible:ring-offset-2 peer-focus-visible:ring-offset-surface-subtle peer-checked:bg-indigo-600 peer-checked:border-indigo-500 after:content-[''] after:absolute after:top-[2px] after:left-[2px] after:bg-white after:rounded-full after:h-4 after:w-4 after:transition-transform peer-checked:after:translate-x-4 peer-disabled:opacity-50" />
      </label>
    </div>
  );
};
