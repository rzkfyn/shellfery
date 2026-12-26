// End-to-end check of "Update and restart", run by .github/workflows/native.yml after packaging.
// It installs the package in dist/, puts the `update-test` build in its place, serves the package
// as a newer release on 127.0.0.1 and lets the app update itself.
//
// Needs VERSION (of the package) and TEST_BINARY (the `update-test` build). Installs for the
// current user, so it is meant for a throwaway CI machine only.
import { $ } from 'bun';
import { createHash } from 'node:crypto';
import { chmodSync, copyFileSync, cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, realpathSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';

const version = process.env.VERSION!;
const testBinary = resolve(process.env.TEST_BINARY!);
const windows = process.platform === 'win32';
const mac = process.platform === 'darwin';
if (!process.env.CI) throw new Error('This installs the app: run it in CI only.');

// Resolved, because the running process is listed with the real path.
const work = realpathSync(mkdtempSync(join(tmpdir(), 'update-e2e-')));
const log = join(work, 'update.log');
const serve = join(work, 'serve');
mkdirSync(serve);

const suffix = windows ? '-windows-x64-setup.exe' : mac ? '.dmg' : '.tar.gz';
const name = readdirSync('dist').find((f) => f.endsWith(suffix) && f.includes(version))!;
if (!name) throw new Error(`no ${suffix} package in dist/`);
const packagePath = join(serve, name);
copyFileSync(join('dist', name), packagePath);

// Two throwaway keys: the app gets the first one's public half.
const cli = '@tauri-apps/cli@2.11.4';
async function signature(key: string) {
  const path = join(work, key);
  await $`bunx ${cli} signer generate --ci -p throwaway -w ${path} -f`.quiet();
  await $`bunx ${cli} signer sign -f ${path} -p throwaway ${packagePath}`.quiet();
  return readFileSync(`${packagePath}.sig`, 'utf8');
}
const good = await signature('right');
const bad = await signature('wrong');
const publicKey = readFileSync(join(work, 'right.pub'), 'utf8').trim();

let served = good;
let requests = 0;
const server = Bun.serve({
  hostname: '127.0.0.1',
  port: 0,
  idleTimeout: 120,
  fetch(request) {
    requests++;
    const path = new URL(request.url).pathname;
    const asset = (file: string, size: number) => ({
      // GitHub sends both addresses.
      url: 'https://example.invalid/api/asset',
      name: file,
      size,
      browser_download_url: `http://127.0.0.1:${server.port}/${encodeURIComponent(file)}`,
    });
    if (path === '/releases') {
      return Response.json([
        {
          tag_name: `gpui-v${version}`,
          html_url: 'https://example.invalid/release',
          assets: [asset(name, Bun.file(packagePath).size), asset(`${name}.sig`, served.length)],
        },
      ]);
    }
    if (path === `/${name}`) return new Response(Bun.file(packagePath));
    if (path === `/${name}.sig`) return new Response(served);
    return new Response('not found', { status: 404 });
  },
});

// Install the package as a user would.
let exe: string;
if (windows) {
  const dir = join(process.env.LOCALAPPDATA!, 'Programs', 'ShellFerry Native');
  await $`${packagePath} /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /SP-`;
  exe = join(dir, 'shellferry-native.exe');
} else if (mac) {
  const mount = join(work, 'mount');
  const app = join(work, 'ShellFerry Native.app');
  mkdirSync(mount);
  await $`hdiutil attach -nobrowse -readonly -noautoopen -mountpoint ${mount} ${packagePath}`.quiet();
  await $`ditto ${join(mount, 'ShellFerry Native.app')} ${app}`;
  await $`hdiutil detach ${mount} -force`.quiet();
  exe = join(app, 'Contents', 'MacOS', 'shellferry-native');
} else {
  await $`tar -xzf ${packagePath} -C ${work}`;
  exe = join(work, name.slice(0, -'.tar.gz'.length), 'shellferry-native');
}

const hash = () => (existsSync(exe) ? createHash('sha256').update(readFileSync(exe)).digest('hex') : '');
const packaged = hash();

async function running(): Promise<number[]> {
  if (windows) {
    const out = await $`powershell -NoProfile -Command ${`(Get-Process shellferry-native -ErrorAction SilentlyContinue | Where-Object Path -eq '${exe}').Id`}`.nothrow().text();
    return out.split(/\s+/).filter(Boolean).map(Number);
  }
  const out = await $`ps -axww -o pid=,command=`.text();
  return out
    .split('\n')
    .map((line) => line.trim().match(/^(\d+)\s+(.*)$/))
    .filter((m) => m && (m[2] === exe || m[2]!.startsWith(`${exe} `)))
    .map((m) => Number(m![1]));
}

async function killAll() {
  for (const pid of await running()) process.kill(pid);
  for (let i = 0; i < 100 && (await running()).length; i++) await Bun.sleep(200);
  // A dying process leaves the list before it frees the single-instance lock. Until then the next
  // start takes it for a running app and quits.
  await app?.exited;
}

const logged = () => (existsSync(log) ? readFileSync(log, 'utf8') : '');

async function until(what: string, seconds: number, done: () => boolean | Promise<boolean>) {
  for (const end = Date.now() + seconds * 1000; Date.now() < end; await Bun.sleep(1000)) {
    if (await done()) return;
  }
  const state = `exit code ${app?.exitCode}, running ${await running()}, server requests ${requests}`;
  throw new Error(`timed out waiting for ${what}: ${state}\nupdate log:\n${logged()}`);
}

let app: Bun.Subprocess | undefined;

function start() {
  rmSync(log, { force: true });
  requests = 0;
  return (app = Bun.spawn([exe], {
    env: {
      ...process.env,
      SHELLFERRY_UPDATE_URL: `http://127.0.0.1:${server.port}/releases`,
      SHELLFERRY_UPDATE_KEY: publicKey,
      SHELLFERRY_UPDATE_VERSION: '0.0.0',
      SHELLFERRY_UPDATE_LOG: log,
    },
    stdout: 'inherit',
    stderr: 'inherit',
  }));
}

function check(ok: boolean, what: string) {
  if (!ok) throw new Error(`failed: ${what}\nupdate log:\n${logged()}`);
  console.log(`ok: ${what}`);
}

try {
  // The package's own binary must not listen to the test variables.
  const release = start();
  await Bun.sleep(20_000);
  check(release.exitCode === null, 'the packaged app is running');
  check(requests === 0 && logged() === '' && hash() === packaged, 'the packaged app ignores the test variables');
  await killAll();

  rmSync(exe);
  copyFileSync(testBinary, exe);
  chmodSync(exe, 0o755);
  if (mac) await $`codesign --force --sign - ${resolve(exe, '../../..')}`;
  const test = hash();
  check(test !== packaged, 'the test build is in place');

  served = bad;
  const refused = start();
  await until('the refusal', 120, () => logged().includes('failed:'));
  await Bun.sleep(5000);
  check(logged().includes('does not match'), 'a wrong signature is refused');
  check(refused.exitCode === null && hash() === test, 'a refused update changes nothing');
  await killAll();

  served = good;
  const old = start();
  await until('the new version to be installed and running', 240, async () => {
    if (old.exitCode === null || hash() !== packaged) return false;
    return (await running()).length > 0;
  });
  await Bun.sleep(10_000);
  check(hash() === packaged, 'the installed binary is the packaged one');
  check((await running()).length === 1, 'the app is running again');
} finally {
  await killAll();
  server.stop(true);
}
process.exit(0);
