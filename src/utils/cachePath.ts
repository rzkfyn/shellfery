import { joinLocalPath } from './pathUtils';
import { isWindows } from './platform';

/** 64-bit FNV-1a, hex. Lowercase, so distinct values stay distinct on case-insensitive disks. */
function hash(text: string): string {
  let h = BigInt('0xcbf29ce484222325');
  for (const byte of new TextEncoder().encode(text)) {
    h = BigInt.asUintN(64, (h ^ BigInt(byte)) * BigInt('0x100000001b3'));
  }
  return h.toString(16).padStart(16, '0');
}

/** The remote file name, adjusted only where the local OS cannot store it. */
function localFileName(name: string, windows: boolean): string {
  if (name === '' || name === '.' || name === '..') return 'file';
  let safe = name;
  if (windows) {
    safe = safe.replace(/[<>:"|?*\u0000-\u001f]/g, '_').replace(/[. ]+$/, (tail) => '_'.repeat(tail.length));
    if (/^(con|prn|aux|nul|com[1-9]|lpt[1-9])(\..*)?$/i.test(safe)) safe = `_${safe}`;
  }
  return safe;
}

/**
 * Local cache location for a remote file: `<cache>/<kind>/<hash of session and full path>/<name>`.
 * `edit` files are watched and uploaded on change, so copy/drag-out downloads ("export") stay apart.
 */
export function remoteCachePath(
  sessionId: string,
  remotePath: string,
  kind: 'edit' | 'export',
  windows: boolean = isWindows
): { dir: string; file: string } {
  // The backend reads "\" as "/", which would open (and later overwrite) a different remote file.
  if (remotePath.includes('\\')) {
    throw new Error(`"${remotePath}" contains a backslash, which is not supported for local copies`);
  }
  const name = remotePath.split('/').filter(Boolean).pop() ?? '';
  const dir = joinLocalPath('~', '.openterm', 'openterm-remote-cache', kind, hash(`${sessionId}\0${remotePath}`));
  return { dir, file: joinLocalPath(dir, localFileName(name, windows)) };
}
