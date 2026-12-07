// DXF → DWG mit GNU LibreDWG (dxf2dwg.exe). Nur in der Desktop-App.
// Fertige App: resources/libredwg, Entwicklung: vendor/libredwg.
const fs = require('fs');
const path = require('path');
const os = require('os');
const { execFile } = require('child_process');

module.exports = function register(ipcMain, { toolDir }) {
  const dir = () => toolDir('libredwg', ['libredwg'], 'dxf2dwg.exe');
  ipcMain.handle('dwg-available', () => !!dir());
  ipcMain.handle('dxf-to-dwg', async (_e, dxf, version = 'r2000') => {
    const bin = dir();
    if (!bin) throw new Error('Der DWG-Schreiber (LibreDWG) fehlt in dieser Version.');
    if (!/^r(14|2000|2004|2007|2010|2013|2018)$/.test(version)) throw new Error('Unbekannte DWG-Version.');
    const work = fs.mkdtempSync(path.join(os.tmpdir(), 'opensuite-dwg-'));
    const inp = path.join(work, 'plan.dxf'), out = path.join(work, 'plan.dwg');
    try {
      fs.writeFileSync(inp, typeof dxf === 'string' ? dxf : Buffer.from(dxf));
      const log = await new Promise((resolve, reject) => {
        execFile(path.join(bin, 'dxf2dwg.exe'), ['-y', '--as', version, '-o', out, inp], { cwd: bin, windowsHide: true, timeout: 120000, maxBuffer: 16 << 20 }, (err, so, se) => {
          const text = String(so) + String(se);
          if (err && !fs.existsSync(out)) reject(new Error('DWG schreiben fehlgeschlagen: ' + (text.split(/\r?\n/).filter((l) => /error/i.test(l)).slice(-2).join(' ') || err.message)));
          else resolve(text);
        });
      });
      if (!fs.existsSync(out) || fs.statSync(out).size < 200) throw new Error('DWG schreiben fehlgeschlagen. ' + log.split(/\r?\n/).filter((l) => /error/i.test(l)).slice(-2).join(' '));
      return new Uint8Array(fs.readFileSync(out));
    } finally {
      fs.rmSync(work, { recursive: true, force: true });
    }
  });
};
