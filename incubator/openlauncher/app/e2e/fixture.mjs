import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

const put = (p, text) => { mkdirSync(join(p, '..'), { recursive: true }); writeFileSync(p, text); };
const vdf = (p) => p.replaceAll('\\', '\\\\');

export const STEAM = [
  { id: '1003450', name: 'Orbital Drift', dir: 'Orbital Drift', size: 7_516_192_768, files: 3 },
  { id: '1047120', name: 'Hollow Keep', dir: 'HollowKeep', size: 21_474_836_480, files: 2 },
  { id: '1122010', name: 'Pixel Harbor', dir: 'Pixel Harbor', size: 1_288_490_188, files: 1 },
  { id: '1204560', name: 'Signal Lost', dir: 'SignalLost', size: 34_359_738_368, files: 2 },
  { id: '1301870', name: 'Tiny Tactics', dir: 'Tiny Tactics', size: 966_367_641, files: 1 },
  { id: '1405210', name: 'Northwind Rally', dir: 'Northwind Rally', size: 45_097_156_608, files: 2, updating: true },
];

export const SHORTCUTS = [
  { appid: 0x9a7f31c2, name: 'Paper Comet' },
  { name: 'Rusty Gearbox' },
];
export const HIDDEN_SHORTCUT = 'Hidden Harvest';
export const shortcutUrl = (appid) => `steam://rungameid/${(BigInt(appid) << 32n) | 0x02000000n}`;

function shortcutsVdf(list) {
  const z = Buffer.from([0]);
  const str = (k, v) => Buffer.concat([Buffer.from([1]), Buffer.from(k), z, Buffer.from(v), z]);
  const int = (k, v) => { const n = Buffer.alloc(4); n.writeUInt32LE(v); return Buffer.concat([Buffer.from([2]), Buffer.from(k), z, n]); };
  const end = Buffer.from([8, 8]);
  return Buffer.concat([
    Buffer.from('\0shortcuts\0'),
    ...list.flatMap((s, i) => [
      Buffer.from(`\0${i}\0`), ...(s.appid ? [int('appid', s.appid)] : []), str(s.appid ? 'AppName' : 'appname', s.name), str(s.appid ? 'Exe' : 'exe', '"/opt/synthetic/run"'),
      str('StartDir', '"/opt/synthetic"'), int('IsHidden', s.hidden ? 1 : 0), Buffer.from('\0tags\0'), end,
    ]),
    end,
  ]);
}

export function fileBytes(g) {
  return Array.from({ length: g.files }, (_, i) => 1000 * (i + 1) + Number(g.id.slice(-3))).reduce((a, b) => a + b, 0);
}

function steamRoot(root) {
  if (process.platform === 'win32') return join(root, 'Program Files (x86)', 'Steam');
  if (process.platform === 'darwin') return join(root, 'home', 'Library', 'Application Support', 'Steam');
  return join(root, 'home', '.local', 'share', 'Steam');
}

export function makeRoot(root) {
  const steam = steamRoot(root);
  const lib2 = join(root, 'Games', 'SteamLibrary');
  put(join(steam, 'steamapps', 'libraryfolders.vdf'), `// SYNTHETIC FIXTURE\n"libraryfolders"\n{\n\t"0"\n\t{\n\t\t"path"\t\t"${vdf(steam)}"\n\t}\n\t"1"\n\t{\n\t\t"path"\t\t"${vdf(lib2)}"\n\t}\n}\n`);
  STEAM.forEach((g, i) => {
    const lib = i < 4 ? steam : lib2;
    put(join(lib, 'steamapps', `appmanifest_${g.id}.acf`), `// SYNTHETIC FIXTURE\n"AppState"\n{\n\t"appid"\t\t"${g.id}"\n\t"name"\t\t"${g.name}"\n\t"StateFlags"\t\t"${g.updating ? 1026 : 4}"\n\t"installdir"\t\t"${g.dir}"\n\t"SizeOnDisk"\t\t"${g.size}"\n\t"buildid"\t\t"${10000 + i}"\n}\n`);
    for (let f = 0; f < g.files; f++) put(join(lib, 'steamapps', 'common', g.dir, `data${f}.pak`), Buffer.alloc(1000 * (f + 1) + Number(g.id.slice(-3)), f));
  });
  put(join(lib2, 'steamapps', 'appmanifest_99.acf'), '// SYNTHETIC FIXTURE: broken\n"AppState"\n{\n\t"appid"\t\t"99"\n\t"name"\t\t"Cut');
  put(join(steam, 'userdata', '10001', 'config', 'shortcuts.vdf'), shortcutsVdf([...SHORTCUTS, { appid: 5, name: HIDDEN_SHORTCUT, hidden: true }]));
  put(join(steam, 'userdata', '10002', 'config', 'shortcuts.vdf'), shortcutsVdf(SHORTCUTS).subarray(0, 40));
  if (process.platform === 'win32') {
    const man = join(root, 'ProgramData', 'Epic', 'EpicGamesLauncher', 'Data', 'Manifests');
    put(join(man, 'A1.item'), JSON.stringify({ _fixture: 'SYNTHETIC', DisplayName: 'Glass Canyon', AppName: 'GlassCanyon', InstallLocation: join(root, 'Epic Games', 'GlassCanyon'), LaunchExecutable: 'GlassCanyon.exe', InstallSize: 16_106_127_360, CatalogNamespace: 'ns01', CatalogItemId: 'item01', MainGameAppName: 'GlassCanyon' }));
    put(join(root, 'Program Files (x86)', 'GOG Galaxy', 'Games', 'Ember Vale', 'goggame-1400000001.info'), JSON.stringify({ _fixture: 'SYNTHETIC', gameId: '1400000001', rootGameId: '1400000001', name: 'Ember Vale', playTasks: [{ isPrimary: true, type: 'FileTask', category: 'game', path: 'bin\\ember.exe', arguments: '-windowed', workingDir: 'bin' }] }));
  } else if (process.platform === 'linux') {
    const heroic = join(root, 'home', '.config', 'heroic');
    put(join(heroic, 'legendaryConfig', 'legendary', 'installed.json'), JSON.stringify({ GlassCanyon: { app_name: 'GlassCanyon', title: 'Glass Canyon', install_path: join(root, 'Games', 'Heroic', 'GlassCanyon'), install_size: 16_106_127_360, platform: 'Windows', version: '1.4', is_dlc: false } }, null, 1));
    put(join(heroic, 'gog_store', 'installed.json'), JSON.stringify({ _fixture: 'SYNTHETIC', installed: [{ appName: '1400000001', install_path: join(root, 'Games', 'Heroic', 'Ember Vale'), platform: 'windows', version: '2.1' }] }));
    put(join(heroic, 'gog_store', 'library.json'), JSON.stringify({ _fixture: 'SYNTHETIC', games: [{ app_name: '1400000001', title: 'Ember Vale' }] }));
    const lutris = join(root, 'home', '.local', 'share', 'lutris', 'games');
    put(join(lutris, 'retro-arcade-collection-1700000000.yml'), `# SYNTHETIC FIXTURE\ngame:\n  exe: ${join(root, 'Games', 'retro', 'arcade.sh')}\n  working_dir: ${join(root, 'Games', 'retro')}\nlinux: {}\n`);
    put(join(root, 'home', 'GOG Games', 'Moss Garden', 'gameinfo'), 'Moss Garden\n1.0.2\n');
    put(join(root, 'home', 'GOG Games', 'Moss Garden', 'start.sh'), '#!/bin/sh\n# SYNTHETIC FIXTURE\nexit 0\n');
  }
  return { steam, lib2 };
}

export function historyExport(key) {
  const day = 86_400_000;
  const base = Date.UTC(2026, 10, 20, 18, 0);
  const plays = [];
  [[0, 95], [2, 40], [5, 130], [9, 62]].forEach(([d, min], i) => {
    const s = `s-fixture-${i}`;
    plays.push({ t: 'start', session: s, key, at: base + d * day, tracked: true, command: 'synthetic' });
    plays.push({ t: 'end', session: s, at: base + d * day + min * 60_000, exit: 0 });
  });
  plays.push({ t: 'start', session: 's-fixture-store', key: 'steam:1047120', at: base + 7 * day, tracked: false, command: 'synthetic' });
  return {
    format: 'openlauncher-export', version: 1, exported_at: '2026-12-01T10:00:00Z', app_version: 'fixture',
    entries: [], meta: { 'steam:1047120': { favourite: true, tags: ['Co-op'] }, 'steam:1003450': { favourite: true, tags: ['Racing', 'Co-op'] } }, plays,
  };
}
