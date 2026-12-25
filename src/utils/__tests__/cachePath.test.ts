import { describe, it, expect } from 'vitest';
import { remoteCachePath } from '../cachePath';

const file = (path: string, windows = true) => remoteCachePath('s1', path, 'edit', windows).file;

describe('remoteCachePath', () => {
  it('never shares a path between remote files with the same basename', () => {
    const paths = ['/a/config', '/b/config', '/a/Config', '/A/config', '/a/b/config', 'config', './config'];
    // Compared case-insensitively, as Windows and macOS disks do.
    expect(new Set(paths.map((p) => file(p).toLowerCase())).size).toBe(paths.length);
    expect(file('/a/config')).not.toBe(remoteCachePath('s2', '/a/config', 'edit', true).file);
    expect(file('/a/config')).not.toBe(remoteCachePath('s1', '/a/config', 'export', true).file);
  });

  it('is stable and keeps the original file name', () => {
    expect(file('/a/app.tar.gz')).toBe(file('/a/app.tar.gz'));
    expect(file('/a/app.tar.gz')).toMatch(/\/edit\/[0-9a-f]{16}\/app\.tar\.gz$/);
    expect(file('/a/.env')).toMatch(/\/\.env$/);
  });

  it('replaces names Windows cannot store, only on Windows', () => {
    expect(file('/a/log:12?.txt')).toMatch(/\/log_12_\.txt$/);
    expect(file('/a/nul.txt')).toMatch(/\/_nul\.txt$/);
    expect(file('/a/dots..')).toMatch(/\/dots__$/);
    expect(file('/a/..')).toMatch(/\/file$/);
    expect(file('/a/log:12?.txt', false)).toMatch(/\/log:12\?\.txt$/);
  });

  it('rejects backslashes, which the backend would treat as separators', () => {
    expect(() => file('/a/x\\y')).toThrow(/backslash/);
  });
});
