import React, { useState, useId } from 'react';
import { X, Shield } from 'lucide-react';
import { Dialog } from '../Common/Dialog';
import { btnPrimaryCls, btnSecondaryCls, iconBtnCls } from '../Common/ui';

interface ChmodModalProps {
  isOpen: boolean;
  fileName: string;
  currentMode?: number;
  onConfirm: (mode: number) => void;
  onClose: () => void;
}

export const ChmodModal: React.FC<ChmodModalProps> = ({
  isOpen,
  fileName,
  currentMode = 0o644,
  onConfirm,
  onClose,
}) => {
  const initialPerms = (currentMode || 0o644) & 0o777;

  const [ownerR, setOwnerR] = useState(Boolean(initialPerms & 0o400));
  const [ownerW, setOwnerW] = useState(Boolean(initialPerms & 0o200));
  const [ownerX, setOwnerX] = useState(Boolean(initialPerms & 0o100));

  const [groupR, setGroupR] = useState(Boolean(initialPerms & 0o040));
  const [groupW, setGroupW] = useState(Boolean(initialPerms & 0o020));
  const [groupX, setGroupX] = useState(Boolean(initialPerms & 0o010));

  const [othersR, setOthersR] = useState(Boolean(initialPerms & 0o004));
  const [othersW, setOthersW] = useState(Boolean(initialPerms & 0o002));
  const [othersX, setOthersX] = useState(Boolean(initialPerms & 0o001));
  const titleId = useId();

  if (!isOpen) return null;

  const ownerVal = (ownerR ? 4 : 0) + (ownerW ? 2 : 0) + (ownerX ? 1 : 0);
  const groupVal = (groupR ? 4 : 0) + (groupW ? 2 : 0) + (groupX ? 1 : 0);
  const othersVal = (othersR ? 4 : 0) + (othersW ? 2 : 0) + (othersX ? 1 : 0);
  const octalMode = (ownerVal << 6) | (groupVal << 3) | othersVal;
  const octalString = `0${ownerVal}${groupVal}${othersVal}`;

  const handleSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    onConfirm(octalMode);
  };

  const checkboxCls =
    'rounded accent-indigo-500 cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-indigo-500';

  return (
    <Dialog
      isOpen={isOpen}
      onClose={onClose}
      ariaLabelledBy={titleId}
      maxWidthClass="max-w-sm"
      className="p-4"
    >
      <div className="flex items-center justify-between pb-3 border-b border-line">
        <div className="flex items-center gap-2">
          <Shield className="h-4 w-4 text-indigo-400" />
          <h3 id={titleId} className="text-xs font-semibold uppercase tracking-wider text-slate-200">
            Change Permissions
          </h3>
        </div>
        <button type="button" onClick={onClose} aria-label="Close" className={iconBtnCls}>
          <X className="h-3.5 w-3.5" />
        </button>
      </div>

      <form onSubmit={handleSubmit} className="mt-3 space-y-4">
        <div className="text-xs text-slate-300 truncate">
          Target: <span className="font-mono text-white font-semibold">{fileName}</span>
        </div>

        <div className="grid grid-cols-4 gap-2 text-center text-xs font-mono">
          <div className="text-left font-sans text-slate-400">Class</div>
          <div className="text-slate-400">Read (4)</div>
          <div className="text-slate-400">Write (2)</div>
          <div className="text-slate-400">Exec (1)</div>

          {/* Owner */}
          <div className="text-left font-sans text-slate-200">Owner</div>
          <div className="flex justify-center">
            <input type="checkbox" aria-label="Owner read" checked={ownerR} onChange={(e) => setOwnerR(e.target.checked)} className={checkboxCls} />
          </div>
          <div className="flex justify-center">
            <input type="checkbox" aria-label="Owner write" checked={ownerW} onChange={(e) => setOwnerW(e.target.checked)} className={checkboxCls} />
          </div>
          <div className="flex justify-center">
            <input type="checkbox" aria-label="Owner execute" checked={ownerX} onChange={(e) => setOwnerX(e.target.checked)} className={checkboxCls} />
          </div>

          {/* Group */}
          <div className="text-left font-sans text-slate-200">Group</div>
          <div className="flex justify-center">
            <input type="checkbox" aria-label="Group read" checked={groupR} onChange={(e) => setGroupR(e.target.checked)} className={checkboxCls} />
          </div>
          <div className="flex justify-center">
            <input type="checkbox" aria-label="Group write" checked={groupW} onChange={(e) => setGroupW(e.target.checked)} className={checkboxCls} />
          </div>
          <div className="flex justify-center">
            <input type="checkbox" aria-label="Group execute" checked={groupX} onChange={(e) => setGroupX(e.target.checked)} className={checkboxCls} />
          </div>

          {/* Others */}
          <div className="text-left font-sans text-slate-200">Public</div>
          <div className="flex justify-center">
            <input type="checkbox" aria-label="Public read" checked={othersR} onChange={(e) => setOthersR(e.target.checked)} className={checkboxCls} />
          </div>
          <div className="flex justify-center">
            <input type="checkbox" aria-label="Public write" checked={othersW} onChange={(e) => setOthersW(e.target.checked)} className={checkboxCls} />
          </div>
          <div className="flex justify-center">
            <input type="checkbox" aria-label="Public execute" checked={othersX} onChange={(e) => setOthersX(e.target.checked)} className={checkboxCls} />
          </div>
        </div>

        <div className="flex items-center justify-between bg-app border border-line rounded px-3 py-2 text-xs">
          <span className="text-slate-300">Octal Mode:</span>
          <span className="font-mono text-indigo-400 font-bold">{octalString}</span>
        </div>

        <div className="flex justify-end gap-2 pt-1">
          <button type="button" onClick={onClose} className={btnSecondaryCls}>
            Cancel
          </button>
          <button type="submit" className={btnPrimaryCls}>
            Apply (chmod)
          </button>
        </div>
      </form>
    </Dialog>
  );
};
