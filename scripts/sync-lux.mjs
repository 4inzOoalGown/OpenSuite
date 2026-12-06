// Holt den Lichtplaner in die Suite: baut ihn und kopiert App, Desktop-Funktionen und Symbol nach programs/lux/.
// Ordner: LUX_DIR=…  oder  ../Lichtplaner  oder  Desktop\Lichtplaner
import fs from 'fs';
import path from 'path';
import os from 'os';
import { execSync } from 'child_process';

const cands = [process.env.LUX_DIR, path.resolve('..', 'Lichtplaner'), path.join(os.homedir(), 'Desktop', 'Lichtplaner')].filter(Boolean);
const src = cands.find((d) => fs.existsSync(path.join(d, 'electron', 'ipc.cjs')));
if (!src) { console.error('Lichtplaner nicht gefunden (gesucht: ' + cands.join(', ') + '). LUX_DIR setzen.'); process.exit(1); }
console.log('Lichtplaner:', src);
if (!process.argv.includes('--no-build')) execSync('npm run build', { cwd: src, stdio: 'inherit' });

const dst = path.resolve('programs', 'lux');
fs.rmSync(dst, { recursive: true, force: true });
fs.mkdirSync(path.join(dst, 'electron'), { recursive: true });
fs.cpSync(path.join(src, 'dist'), path.join(dst, 'app'), { recursive: true });
for (const f of ['ipc.cjs', 'preload.cjs']) fs.copyFileSync(path.join(src, 'electron', f), path.join(dst, 'electron', f));
if (fs.existsSync(path.join(src, 'build', 'icon.png'))) fs.copyFileSync(path.join(src, 'build', 'icon.png'), path.join(dst, 'icon.png'));
const pkg = JSON.parse(fs.readFileSync(path.join(src, 'package.json'), 'utf8'));
fs.writeFileSync(path.join(dst, 'info.json'), JSON.stringify({ id: 'lux', name: pkg.productName || 'Lichtplaner', version: pkg.version, description: pkg.description, synced: new Date().toISOString() }, null, 2));
const size = (d) => fs.readdirSync(d, { withFileTypes: true }).reduce((a, e) => a + (e.isDirectory() ? size(path.join(d, e.name)) : fs.statSync(path.join(d, e.name)).size), 0);
console.log(`programs/lux: Lichtplaner ${pkg.version}, ${(size(dst) / 1048576).toFixed(1)} MB`);
