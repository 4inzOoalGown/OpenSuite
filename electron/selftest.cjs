// Selbsttest der Desktop-Funktionen: echtes ffmpeg, HTML→PDF (Chromium-Druck), Speichern in Ordner.
// Start: npx electron . --selftest   (Fenster bleibt unsichtbar, Ergebnis auf der Konsole)
const fs = require('fs');
const path = require('path');
const os = require('os');
const { app } = require('electron');

module.exports = (win, suite) => {
  const FX = process.env.OS_FIXTURES || path.join(__dirname, '..', 'tests', 'fixtures');
  // In der fertigen App fehlen die Testdateien: dann nur Launcher und Lichtplaner prüfen
  const HAVE_FX = fs.existsSync(path.join(FX, 'clip.mp4'));
  const files = HAVE_FX ? ['clip.mp4', 'ton.wav', 'offerte.docx', 'notiz.md', 'plan.pdf'].map((n) => ({ n, b64: fs.readFileSync(path.join(FX, n)).toString('base64') })) : [];
  const outDir = fs.mkdtempSync(path.join(os.tmpdir(), 'opensuite-out-'));
  const script = `(async () => {
    while (!window.__engine) await new Promise((r) => setTimeout(r, 50));
    const E = window.__engine, api = window.opensuite, res = [];
    const F = {};
    for (const f of ${JSON.stringify(files)}) F[f.n] = new File([Uint8Array.from(atob(f.b64), (c) => c.charCodeAt(0))], f.n);
    const O = { quality: 0.9, maxW: 0, maxH: 0, videoQ: 'mittel', audioKbps: 192, gifFps: 12, pdfDpi: 150, cadScale: 1, cadText: true, cadFills: false, traceColors: 2, csvSep: ';', merge: false };
    const go = async (n, to, check) => {
      const t0 = performance.now(); let prog = 0;
      try {
        const outs = await E.convert(F[n], to, O, { signal: new AbortController().signal, jobId: 'j' + Math.random().toString(36).slice(2), progress: (p) => { prog = Math.max(prog, p); } });
        const head = new Uint8Array(await outs[0].blob.slice(0, 12).arrayBuffer());
        const s = String.fromCharCode(...head);
        res.push({ fall: n + ' → ' + to, ok: check(s, head, outs), info: outs[0].blob.size + ' B, ' + Math.round(performance.now() - t0) + ' ms, Fortschritt ' + Math.round(prog * 100) + ' %' });
        return outs;
      } catch (e) { res.push({ fall: n + ' → ' + to, ok: false, info: String(e && e.message || e) }); return []; }
    };
    const mp4 = await go('clip.mp4', 'mp4', (s) => s.slice(4, 8) === 'ftyp');
    await go('clip.mp4', 'webm', (s, h) => h[0] === 0x1a);
    await go('clip.mp4', 'gif', (s) => s.startsWith('GIF8'));
    await go('ton.wav', 'mp3', (s, h) => s.startsWith('ID3') || h[0] === 0xff);
    await go('ton.wav', 'flac', (s) => s.startsWith('fLaC'));
    const pdf = await go('offerte.docx', 'pdf', (s) => s.startsWith('%PDF'));
    await go('notiz.md', 'pdf', (s) => s.startsWith('%PDF'));
    await go('plan.pdf', 'dxf', (s) => s.includes('0'));
    const saved = await api.saveFiles(${JSON.stringify(outDir)}, await Promise.all([...mp4, ...pdf, ...pdf].map(async (o) => ({ name: o.name, data: new Uint8Array(await o.blob.arrayBuffer()) }))));
    res.push({ fall: 'In Ordner speichern (ohne Überschreiben)', ok: saved.length === 3 && saved[2].includes('(2)'), info: saved.map((p) => p.split(/[\\/]/).pop()).join(', ') });
    return res;
  })()`;
  win.webContents.once('did-finish-load', async () => {
    let code = 1;
    try {
      const res = HAVE_FX ? await win.webContents.executeJavaScript(script, true) : [];
      // Mitgeliefertes ffmpeg (auch in der fertigen, portablen App): erzeugter Ton → MP3
      const ff = await win.webContents.executeJavaScript(`(async () => {
        while (!window.__engine) await new Promise((r) => setTimeout(r, 50));
        const n = 22050, b = new DataView(new ArrayBuffer(44 + n * 2)), w = (o, s) => [...s].forEach((c, i) => b.setUint8(o + i, c.charCodeAt(0)));
        w(0, 'RIFF'); b.setUint32(4, 36 + n * 2, true); w(8, 'WAVEfmt '); b.setUint32(16, 16, true); b.setUint16(20, 1, true); b.setUint16(22, 1, true);
        b.setUint32(24, 22050, true); b.setUint32(28, 44100, true); b.setUint16(32, 2, true); b.setUint16(34, 16, true); w(36, 'data'); b.setUint32(40, n * 2, true);
        for (let i = 0; i < n; i++) b.setInt16(44 + i * 2, Math.sin(i / 10) * 8000, true);
        const O = { quality: 0.9, maxW: 0, maxH: 0, videoQ: 'mittel', audioKbps: 128, gifFps: 12, pdfDpi: 150, cadScale: 1, cadText: true, cadFills: false, traceColors: 2, csvSep: ';', merge: false };
        try { const o = await window.__engine.convert(new File([b.buffer], 'ton.wav'), 'mp3', O, { signal: new AbortController().signal, jobId: 'ff1', progress: () => {} }); return o[0].blob.size; } catch (e) { return String(e && e.message || e); }
      })()`);
      res.push({ fall: 'Mitgeliefertes ffmpeg: WAV → MP3', ok: typeof ff === 'number' && ff > 1000, info: String(ff) + (typeof ff === 'number' ? ' B' : '') });
      // Launcher: Programme in eigenen Fenstern starten
      const wait = (w) => new Promise((r) => (w.webContents.isLoading() ? w.webContents.once('did-finish-load', r) : r()));
      const progs = await win.webContents.executeJavaScript('window.opensuite.programs()');
      res.push({ fall: 'Launcher kennt Programme', ok: progs.some((p) => p.id === 'lux') && progs.some((p) => p.id === 'convert'), info: progs.map((p) => p.id + (p.version ? ' ' + p.version : '')).join(', ') });
      const lux = suite.launch('lux'); await wait(lux.window); await new Promise((r) => setTimeout(r, 1500));
      const lr = await lux.window.webContents.executeJavaScript(`(async () => { const lib = await window.lp.libLoad(); await window.lp.libSave(lib); return { app: !!window.__lp, canvas: !!document.querySelector('canvas'), lib: JSON.parse(lib).length, title: document.title }; })()`);
      const dwg = await lux.window.webContents.executeJavaScript(`(async () => { const m = await window.__lp.cad(); try { await m.readDWG(new Uint8Array(4096)); return 'gelesen'; } catch (e) { return String(e && e.message || e); } })()`);
      res.push({ fall: 'Lichtplaner: DWG-Leser (WebAssembly) lädt', ok: !/fetch|compile|wasm|mime|Failed to load|404/i.test(dwg), info: 'Leere DWG ergibt: ' + dwg.slice(0, 120) });
      const luxWorker = fs.readdirSync(path.join(__dirname, '..', 'programs', 'lux', 'app', 'assets')).find((f) => /^worker-.*\.js$/.test(f));
      const wk = await lux.window.webContents.executeJavaScript(`new Promise((res) => { const w = new Worker('./assets/${luxWorker}', { type: 'module' }); w.onerror = (e) => res('Fehler: ' + (e.message || 'Worker lädt nicht')); setTimeout(() => { w.terminate(); res('ok'); }, 800); })`);
      res.push({ fall: 'Lichtplaner: Rechen-Worker lädt', ok: wk === 'ok', info: wk });
      res.push({ fall: 'Lichtplaner startet im eigenen Fenster', ok: lr.app && lr.canvas, info: JSON.stringify(lr) });
      const again = suite.launch('lux');
      res.push({ fall: 'Zweites Starten holt das Fenster nach vorne', ok: again.already === true && suite.running.size === 1 });
      const after = await win.webContents.executeJavaScript('window.opensuite.programs()');
      res.push({ fall: 'Launcher zeigt „läuft“', ok: after.find((p) => p.id === 'lux').running === true });
      // Bibliothek: Typenschild und eine Schiene pro Bereich (Aderfarben)
      const lib = await win.webContents.executeJavaScript(`({ plate: document.querySelector('.plate h2')?.textContent || '', rails: [...document.querySelectorAll('.rail h3')].map((h) => h.textContent), wires: [...document.querySelectorAll('.rail .wire')].map((w) => getComputedStyle(w).backgroundImage !== 'none' || getComputedStyle(w).backgroundColor !== 'rgba(0, 0, 0, 0)').filter(Boolean).length, toolbox: !!document.body.innerText.match(/Elektroplaner-Toolbox/) })`);
      res.push({ fall: 'Bibliothek: Typenschild und fünf Bereiche', ok: !!lib.plate && lib.rails.length === 5 && lib.wires === 5 && !lib.toolbox, info: `${lib.plate}; ${lib.rails.join(', ')}` });
      const cv = suite.launch('convert'); await wait(cv.window); await new Promise((r) => setTimeout(r, 1200));
      const cr = await cv.window.webContents.executeJavaScript(`({ drop: !!document.querySelector('.drop'), nav: !!document.querySelector('.nav'), title: document.title })`);
      res.push({ fall: 'Dateikonverter startet im eigenen Fenster (ohne Launcher-Leiste)', ok: cr.drop && !cr.nav, info: JSON.stringify(cr) });
      for (const t of ['lichtberechnung', 'beleuchtung', 'schema']) {
        const p = progs.find((x) => x.id === t);
        if (!p) { res.push({ fall: `Seite ${t} im Launcher`, ok: false, info: 'fehlt' }); continue; }
        const tw = suite.launch(t); await wait(tw.window);
        const tr = await tw.window.webContents.executeJavaScript(`document.fonts.ready.then(() => ({ title: document.title, fonts: document.fonts.check('600 16px "Barlow Semi Condensed"') && document.fonts.check('400 16px Barlow'), extern: performance.getEntriesByType('resource').filter((r) => !r.name.startsWith(location.origin)).length, inputs: document.querySelectorAll('input,select').length }))`);
        res.push({ fall: `${p.title} startet im eigenen Fenster, offline`, ok: tr.title === p.title && tr.fonts && tr.extern === 0 && tr.inputs > 0, info: JSON.stringify(tr) });
        tw.window.close();
      }
      // Ordner-Vorlagen: echte Ordner anlegen, zweites Mal nichts doppelt, ungültige Namen abgelehnt
      const fbase = fs.mkdtempSync(path.join(os.tmpdir(), 'opensuite-ordner-'));
      const mk = (root, paths) => win.webContents.executeJavaScript(`window.opensuite.makeFolders(${JSON.stringify(fbase)}, ${JSON.stringify(root)}, ${JSON.stringify(paths)}).then((r) => r, (e) => ({ fehler: String(e.message || e) }))`);
      const r1 = await mk('26-104_MFH Seestrasse', ['01_Pläne', '01_Pläne/Elektro', '02_Fotos']);
      const r2 = await mk('26-104_MFH Seestrasse', ['01_Pläne', '03_Neu']);
      const r3 = await mk('x', ['../ausbruch']);
      const r4 = await mk('CON', []);
      const made = fs.existsSync(path.join(fbase, '26-104_MFH Seestrasse', '01_Pläne', 'Elektro')) && fs.existsSync(path.join(fbase, '26-104_MFH Seestrasse', '03_Neu'));
      res.push({ fall: 'Ordner-Vorlagen: Ordner anlegen und ergänzen', ok: made && r1.created === 4 && r2.created === 1 && r2.existed === 2, info: JSON.stringify([r1.created, r2.created, r2.existed]) });
      res.push({ fall: 'Ordner-Vorlagen: ungültige Namen abgelehnt', ok: !!r3.fehler && !!r4.fehler && !fs.existsSync(path.join(fbase, 'ausbruch')), info: [r3.fehler, r4.fehler].join(' | ') });
      fs.rmSync(fbase, { recursive: true, force: true });
      for (const id of ['folders', 'qr']) {
        const w2 = suite.launch(id); await wait(w2.window); await new Promise((r) => setTimeout(r, 900));
        const sel = id === 'qr' ? '.qr' : '.fold';
        const q = await w2.window.webContents.executeJavaScript(`({ title: document.title, ui: !!document.querySelector('${sel}'), nav: !!document.querySelector('.nav') })`);
        res.push({ fall: `${id === 'qr' ? 'QR-Codes' : 'Ordner-Vorlagen'} startet im eigenen Fenster`, ok: q.ui && !q.nav, info: JSON.stringify(q) });
        w2.window.close();
      }
      if (process.env.OS_SELFTEST_SCAN) {
        // Fotos → 3D mit COLMAP (dauert einige Minuten)
        const modes = (process.env.OS_SELFTEST_SCAN || '').split(',').map((x) => x.trim()).filter((x) => x === 'punkte' || x === 'netz');
        for (const mode of modes.length ? modes : ['punkte']) {
          const t1 = Date.now();
          const sr = await win.webContents.executeJavaScript(`(async () => { const files = await window.__scanTest(); try { const r = await window.opensuite.scanRun({ name: 'Selbsttest', quality: 'schnell', order: 'frei', mode: '${mode}', timing: true, files }); const h = (d) => d ? new TextDecoder().decode(d.slice(0, 400)) : ''; return { ok: true, registered: r.registered, total: r.total, cloud: h(r.cloud), mesh: h(r.mesh), method: r.method, notes: r.notes, dir: r.dir }; } catch (e) { return { ok: false, err: String(e.message || e) }; } })()`);
          const cnt = (h, k) => Number((h.match(new RegExp('element ' + k + ' (\\d+)')) || [])[1] || 0);
          const pts = sr.ok ? cnt(sr.cloud, 'vertex') : 0, faces = sr.ok ? cnt(sr.mesh, 'face') : 0;
          res.push({ fall: `Fotos → 3D, ${mode === 'netz' ? 'dichtes Netz' : 'Punktwolke'}`, ok: sr.ok && sr.registered >= 30 && (mode === 'netz' ? faces > 1000 : pts > 500), info: sr.ok ? `${sr.method}: ${sr.registered}/${sr.total} Fotos, ${pts} Punkte${faces ? `, ${faces} Dreiecke` : ''}, ${Math.round((Date.now() - t1) / 1000)} s ${sr.notes.join(' ')}` : sr.err });
          if (sr.ok) try { fs.rmSync(sr.dir, { recursive: true, force: true }); } catch {}
        }
      }
      // NAS: WebDAV gegen einen lokalen Testserver
      let webdavOk = true; try { require.resolve('webdav-server'); } catch { webdavOk = false; } // nur in der Entwicklung vorhanden
      if (webdavOk) try {
        const webdav = require('webdav-server').v2;
        const um = new webdav.SimpleUserManager(); const user = um.addUser('test', 'geheim', false);
        const pm = new webdav.SimplePathPrivilegeManager(); pm.setRights(user, '/', ['all']);
        const srv = new webdav.WebDAVServer({ port: 19876, httpAuthentication: new webdav.HTTPBasicAuthentication(um, 'Test'), privilegeManager: pm });
        await new Promise((r) => srv.start(r));
        const dl = fs.mkdtempSync(path.join(os.tmpdir(), 'opensuite-dav-'));
        const dr = await win.webContents.executeJavaScript(`(async () => {
          const c = { url: 'http://127.0.0.1:19876/', user: 'test', pass: 'geheim', insecure: false }, o = window.opensuite, r = {};
          await o.davMkdir(c, 'Projekte');
          await o.davUpload(c, 'Projekte', [{ name: 'Notiz Ä.txt', data: new TextEncoder().encode('Hallo NAS') }]);
          const xml = await o.davList(c, 'Projekte'); r.liste = (xml.match(/Notiz/g) || []).length;
          await o.davMove(c, 'Projekte/Notiz Ä.txt', 'Projekte/Umbenannt.txt');
          const saved = await o.davDownload(c, [{ path: 'Projekte/Umbenannt.txt', name: 'Umbenannt.txt' }], ${JSON.stringify(dl)}); r.download = saved && saved.length;
          await o.davDelete(c, 'Projekte'); r.nachLoeschen = (await o.davList(c, '')).includes('Projekte');
          try { await o.davList({ ...c, pass: 'falsch' }, ''); r.falsch = 'nicht erkannt'; } catch (e) { r.falsch = String(e.message).replace(/^.*Error: /, ''); }
          return r; })()`);
        const content = fs.existsSync(path.join(dl, 'Umbenannt.txt')) ? fs.readFileSync(path.join(dl, 'Umbenannt.txt'), 'utf8') : '';
        res.push({ fall: 'NAS über WebDAV: Ordner, Hochladen, Umbenennen, Herunterladen, Löschen', ok: dr.liste >= 1 && dr.download === 1 && content === 'Hallo NAS' && dr.nachLoeschen === false && /falsch/.test(dr.falsch), info: JSON.stringify({ ...dr, inhalt: content }) });
        srv.stop(() => {}); fs.rmSync(dl, { recursive: true, force: true });
      } catch (e) { res.push({ fall: 'NAS über WebDAV', ok: false, info: String(e.message || e) }); }
      // Alle neuen Programme im eigenen Fenster
      const NEW = { print: ['.p3', "document.querySelector('.p3-info')?.innerText.includes('cm³')"], scan: ['.scan', 'true'], bim: ['.bim', 'true'], system: ['.sys', "document.querySelector('.sys-card')?.innerText.length > 10 && document.body.innerText.includes('/s') && (document.body.innerText.includes('°C') || !document.body.innerText.includes('NVIDIA')) && document.body.innerText.includes('Als Administrator neu starten')"],
        notes: ['.notes', 'true'], checklist: ['.chk-wrap', 'true'], photos: ['.photos', 'true'], net: ['.netw', 'true'], speech: ['.speech', "!!document.querySelector('.speech-sum')"],
        calc: ['.calc', "document.querySelector('.calc-res')?.innerText.includes('A')"], pdf: ['.pdfe', 'true'], storage: ['.nas-lock', 'true'], cad: ['.cad-canvas', 'true'], circuit: ['.circ-svg', "!!document.querySelector('.circ-svg rect')"],
        board: ['.ph-svg', "document.querySelectorAll('.ph-hole').length === 4 && document.body.innerText.includes('Alle Prüfungen bestanden')"],
        route: ['.tp-svg', "document.querySelectorAll('.tp-bom tbody tr').length > 3"], site: ['.bs', "document.querySelectorAll('.bs-item').length > 0"],
        knx: ['.kx', "document.querySelectorAll('.kx-w').length > 0"], recover: ['.rc-start', "document.body.innerText.includes('Abbild untersuchen')"], trainer: ['.tn-empty', "document.body.innerText.includes('in Überarbeitung')"] };
      for (const [id, [selector, extra]] of Object.entries(NEW)) {
        try {
          const w2 = suite.launch(id); await wait(w2.window); await new Promise((r) => setTimeout(r, id === 'system' ? 9000 : 2500));
          const q = await w2.window.webContents.executeJavaScript(`({ ui: !!document.querySelector('${selector}'), extra: !!(${extra}), title: document.title })`);
          res.push({ fall: `${q.title.replace(' – OpenSuite', '')} startet`, ok: q.ui && q.extra, info: JSON.stringify(q) });
          w2.window.close();
        } catch (e) { res.push({ fall: `${id} startet`, ok: false, info: String(e.message || e) }); }
      }
      // Sprache zu Text (whisper.cpp) mit einer erzeugten deutschen Sprachaufnahme
      const wavPath = path.join(FX, 'diktat.wav');
      if (fs.existsSync(wavPath)) {
        const t2 = Date.now();
        const sp = await win.webContents.executeJavaScript(`window.opensuite.speechRun({ model: 'ggml-small-q5_1.bin', lang: 'de', path: ${JSON.stringify(wavPath)} }).then((r) => r, (e) => ({ err: String(e.message || e) }))`);
        const flat = (sp.text || '').toLowerCase().replace(/\s+/g, ''); const words = ['leitung', 'fertigverlegt', 'montieren', 'verteiler', 'fehlerstromschutzschalter']; const hit = words.filter((w) => flat.includes(w)).length;
        res.push({ fall: 'Sprache zu Text (Deutsch)', ok: hit >= 4, info: sp.err || `${hit}/5 Wörter erkannt, ${Math.round((Date.now() - t2) / 1000)} s: „${(sp.text || '').replace(/\s+/g, ' ')}“` });
      }
      // Update-Prüfung (fertige Version: echtes GitHub; offline zählt als bestanden, es darf nur nichts kaputtgehen)
      try {
        const up = await win.webContents.executeJavaScript('window.opensuite.updateCheck()');
        res.push({ fall: 'Update-Prüfung', ok: !!up.current && (up.newer ? !!up.asset : true), info: up.reason ? `${up.current}: ${up.reason}` : `installiert ${up.current}, auf GitHub ${up.version}${up.newer ? ' (neuer)' : ''}, ZIP ${up.asset ? Math.round(up.asset.size / 1048576) + ' MB' : 'fehlt'}` });
      } catch (e) { res.push({ fall: 'Update-Prüfung', ok: false, info: String(e.message || e) }); }
      // Netzwerk: eigene Adressen und Ping ans Gateway
      try {
        const ni = await win.webContents.executeJavaScript('window.opensuite.netInfo()');
        const gw = ni.adapters.find((x) => x.gateway);
        const pg = gw ? await win.webContents.executeJavaScript(`window.opensuite.netPing(${JSON.stringify(gw.gateway)})`) : null;
        res.push({ fall: 'Netzwerk: Adressen und Ping', ok: ni.adapters.length > 0 && (!gw || pg.ok), info: gw ? `${gw.ip} → Gateway ${gw.gateway}: ${pg.ms} ms` : 'kein Gateway' });
      } catch (e) { res.push({ fall: 'Netzwerk', ok: false, info: String(e.message || e) }); }
      // Baustellenfotos: nummerieren und rückgängig
      if (fs.existsSync(path.join(FX, 'foto.jpg'))) try {
        const pd = fs.mkdtempSync(path.join(os.tmpdir(), 'opensuite-fotos-'));
        const jpg = fs.readFileSync(path.join(FX, 'foto.jpg'));
        ['IMG_0003.jpg', 'IMG_0001.jpg', 'IMG_0002.jpg'].forEach((n, i) => { fs.writeFileSync(path.join(pd, n), jpg); fs.utimesSync(path.join(pd, n), new Date(2026, 0, 1 + i), new Date(2026, 0, 1 + i)); });
        const list = await win.webContents.executeJavaScript(`window.opensuite.photosList(${JSON.stringify(pd)})`);
        const sorted = list.sort((a, b) => a.mtime.localeCompare(b.mtime));
        const pairs = sorted.map((f, i) => ({ from: f.name, to: `Test_${String(i + 1).padStart(2, '0')}_${f.mtime.slice(0, 10)}.jpg` }));
        await win.webContents.executeJavaScript(`window.opensuite.photosRename(${JSON.stringify(pd)}, ${JSON.stringify(pairs)})`);
        const after = fs.readdirSync(pd).filter((f) => f.endsWith('.jpg')).sort();
        await win.webContents.executeJavaScript(`window.opensuite.photosUndo(${JSON.stringify(pd)})`);
        const back = fs.readdirSync(pd).filter((f) => f.endsWith('.jpg')).sort();
        res.push({ fall: 'Baustellenfotos: nummerieren und rückgängig', ok: after.join() === 'Test_01_2026-01-01.jpg,Test_02_2026-01-02.jpg,Test_03_2026-01-03.jpg' && back.join() === 'IMG_0001.jpg,IMG_0002.jpg,IMG_0003.jpg', info: after.join(', ') });
        fs.rmSync(pd, { recursive: true, force: true });
      } catch (e) { res.push({ fall: 'Baustellenfotos', ok: false, info: String(e.message || e) }); }
      // iPhone-Fotos (HEIC): Aufnahmedatum, Umwandeln mit Kameradaten, Fotobericht
      if (fs.existsSync(path.join(FX, 'iphone.heic'))) try {
        const list = await win.webContents.executeJavaScript(`window.opensuite.photosList(${JSON.stringify(FX)})`);
        const taken = (list.find((f) => f.name === 'iphone.heic') || {}).taken;
        const b64 = fs.readFileSync(path.join(FX, 'iphone.heic')).toString('base64');
        const r = await win.webContents.executeJavaScript(`(async () => {
          const X = window.__extra, ty = await X.types(), hm = await X.heic(), rep = await X.report();
          const heic = Uint8Array.from(atob(${JSON.stringify(b64)}), (c) => c.charCodeAt(0));
          const ctx = { progress() {}, log() {}, signal: new AbortController().signal };
          const o = await window.__engine.convert(new File([heic], 'IMG_0001.HEIC'), 'jpg', ty.DEFAULT_OPTS, ctx);
          const u = new Uint8Array(await o[0].blob.arrayBuffer());
          const dat = (new TextDecoder('latin1').decode(u.slice(0, 3000)).match(/\\d{4}:\\d\\d:\\d\\d \\d\\d:\\d\\d:\\d\\d/) || [''])[0];
          const ph = (nr, note) => ({ nr, date: '2026-03-14T07:45:12', note, load: () => hm.decodeHeic(heic) });
          const pdf = await rep.photoReport([ph('01', 'Verteiler UG'), ph('02', 'Äöü € Test'), ph('03', '')], { title: 'Fotobericht', projekt: 'Selbsttest', author: 'OpenSuite', perPage: 2, date: '07.12.2026' }, () => {});
          return { jpg: u.length, dat, pdf: pdf.length, head: new TextDecoder().decode(pdf.slice(0, 5)) };
        })()`);
        res.push({ fall: 'iPhone-Fotos (HEIC): Datum, JPG mit Kameradaten, Fotobericht', ok: taken === '2026-03-14T07:45:12' && r.dat === '2026:03:14 07:45:12' && r.head === '%PDF-' && r.pdf > 5000,
          info: `Aufnahme ${taken}, JPG ${Math.round(r.jpg / 1024)} KB mit ${r.dat}, Bericht ${Math.round(r.pdf / 1024)} KB` });
      } catch (e) { res.push({ fall: 'iPhone-Fotos (HEIC)', ok: false, info: String(e.message || e) }); }
      // Scan und Foto eines Plans → DXF (Mittellinien, gefüllte Fläche als Umriss)
      try {
        const r = await win.webContents.executeJavaScript(`(async () => {
          const ty = await window.__extra.types(), cad = await window.__extra.cad();
          const ctx = { signal: new AbortController().signal, jobId: 'tr', progress: () => {} };
          const c = document.createElement('canvas'); c.width = 2000; c.height = 1400;
          const g = c.getContext('2d'); g.fillStyle = '#fff'; g.fillRect(0, 0, 2000, 1400);
          g.strokeStyle = '#000'; g.lineWidth = 6; g.strokeRect(200, 200, 1600, 1000);
          g.lineWidth = 4; g.beginPath(); g.moveTo(1000, 200); g.lineTo(1000, 1200); g.stroke();
          g.fillStyle = '#000'; g.fillRect(1400, 600, 80, 80);
          // Foto: ungleichmässig belichtet, verrauscht, JPEG
          const gr = g.createLinearGradient(0, 0, 2000, 1400); gr.addColorStop(0, 'rgba(0,0,0,0)'); gr.addColorStop(1, 'rgba(70,60,40,0.5)');
          const f = document.createElement('canvas'); f.width = 2000; f.height = 1400; const fg = f.getContext('2d');
          fg.drawImage(c, 0, 0); fg.globalCompositeOperation = 'multiply'; fg.fillStyle = gr; fg.fillRect(0, 0, 2000, 1400);
          const id = fg.getImageData(0, 0, 2000, 1400); for (let i = 0; i < id.data.length; i += 4) { const n = ((i * 7919) % 41) - 20; id.data[i] += n; id.data[i + 1] += n; id.data[i + 2] += n; } fg.putImageData(id, 0, 0);
          const png = await new Promise((ok) => c.toBlob(ok, 'image/png'));
          const jpg = await new Promise((ok) => f.toBlob(ok, 'image/jpeg', 0.6));
          const scan = (await window.__engine.convert(new File([png], 'scan.png'), 'pdf', ty.DEFAULT_OPTS, ctx))[0].blob;
          const run = async (file) => { const t0 = performance.now(); const o = await window.__engine.convert(file, 'dxf', ty.DEFAULT_OPTS, ctx); const d = await cad.dxfToDrawing(await o[0].blob.text());
            const xs = d.polys.flatMap((p) => p.pts.map((q) => q[0])), ys = d.polys.flatMap((p) => p.pts.map((q) => q[1]));
            const rect = d.polys.some((p) => p.closed && p.pts.length === 4), small = d.polys.some((p) => p.closed && p.pts.length <= 8 && Math.abs(Math.max(...p.pts.map((q) => q[0])) - Math.min(...p.pts.map((q) => q[0])) - (Math.max(...xs) - Math.min(...xs)) * 0.05) < (Math.max(...xs) - Math.min(...xs)) * 0.01);
            return { n: d.polys.length, rect, small, ratio: (Math.max(...xs) - Math.min(...xs)) / (Math.max(...ys) - Math.min(...ys)), ms: Math.round(performance.now() - t0) }; };
          return { pdf: await run(new File([scan], 'scan.pdf')), foto: await run(new File([jpg], 'foto.jpg')) };
        })()`);
        const good = (x) => x.n >= 3 && x.n <= 12 && x.rect && x.small && Math.abs(x.ratio - 1.6) < 0.02;
        res.push({ fall: 'Plan nachzeichnen: gescannte PDF und Foto → DXF', ok: good(r.pdf) && good(r.foto), info: `PDF ${r.pdf.n} Linien (${r.pdf.ms} ms), Foto ${r.foto.n} Linien (${r.foto.ms} ms), Seitenverhältnis ${r.pdf.ratio.toFixed(3)} / ${r.foto.ratio.toFixed(3)}` });
      } catch (e) { res.push({ fall: 'Plan nachzeichnen', ok: false, info: String(e.message || e) }); }
      // DWG schreiben (LibreDWG): eigene DXF mit Linien, Kreis, Bogen und Umlaut-Text → DWG → wieder lesen
      try {
        const r = await win.webContents.executeJavaScript(`(async () => {
          const ty = await window.__extra.types(), cad = await window.__extra.cad();
          const ctx = { signal: new AbortController().signal, jobId: 'dw', progress: () => {} };
          const d = { polys: [{ pts: [[0, 0], [5000, 0], [5000, 3000], [0, 3000]], closed: true, layer: 'WAND', rgb: null }, { pts: [[0, 1500], [2500, 1500]], closed: false, layer: 'WAND', rgb: 0xff0000 }],
            circles: [{ c: [1000, 1000], r: 120, layer: 'ELEKTRO', rgb: null }], arcs: [{ c: [2500, 0], r: 900, a0: 90, a1: 180, layer: 'TUER', rgb: null }],
            texts: [{ p: [300, 2500], h: 250, rot: 0, s: 'Küche 12 m² Ø', layer: 'TEXT', rgb: null }] };
          const t0 = performance.now();
          const o = await window.__engine.convert(new File([cad.writeDxf(d)], 'plan.dxf'), 'dwg', ty.DEFAULT_OPTS, ctx);
          const u = new Uint8Array(await o[0].blob.arrayBuffer());
          const back = await cad.dxfToDrawing(await cad.dwgToDxf(u));
          return { name: o[0].name, ver: new TextDecoder().decode(u.slice(0, 6)), kb: Math.round(u.length / 1024), ms: Math.round(performance.now() - t0),
            polys: back.polys.length, circles: back.circles.length, arcs: back.arcs.length, text: back.texts.map((t) => t.s).join('|'),
            w: Math.max(...back.polys.flatMap((p) => p.pts.map((q) => q[0]))) };
        })()`);
        res.push({ fall: 'DWG schreiben (LibreDWG) und wieder lesen', ok: r.ver === 'AC1015' && r.polys === 2 && r.circles === 1 && r.arcs === 1 && r.text === 'Küche 12 m² Ø' && Math.abs(r.w - 5000) < 0.01,
          info: `${r.name} ${r.ver}, ${r.kb} KB, ${r.ms} ms; zurück: ${r.polys} Linien, ${r.circles} Kreis, ${r.arcs} Bogen, Text „${r.text}“` });
      } catch (e) { res.push({ fall: 'DWG schreiben', ok: false, info: String(e.message || e) }); }
      // Platinenhalter: Testbeispiel 80 × 50, Löcher an der richtigen Stelle, Netz dicht; ungültige Eingabe gesperrt
      try {
        const r = await win.webContents.executeJavaScript(`(async () => {
          const M = await window.__extra.board();
          const v = M.validate(M.DEFAULTS), r = await M.build(v.p), a = M.analyze(r);
          const holes = v.p.holes.map((h) => !M.inside(r, h.x, h.y, 6) && M.inside(r, h.x + 1.85, h.y, 6) && M.inside(r, h.x, h.y, 1.2));
          const bad = structuredClone(M.DEFAULTS); bad.holes[1].x = 82;
          const b = M.validate(bad);
          return { closed: a.closed, tris: r.tris, holes, size: [r.max[0] - r.min[0], r.max[1] - r.min[1], r.max[2] - r.min[2]].map((x) => +x.toFixed(2)), badErr: b.errors.map((e) => e.fix)[0] || '', scad: M.scadText(v.p).includes('[76, 46, 3.2]') };
        })()`);
        res.push({ fall: 'Platinenhalter: Testbeispiel 80 × 50 und ungültige Eingabe', ok: r.closed && r.holes.every(Boolean) && r.size.join() === '90,60,8.5' && /Setze X von Loch 2 auf 1,6 … 78,4 mm/.test(r.badErr) && r.scad,
          info: `${r.size.join(' × ')} mm, ${r.tris} Dreiecke, dicht: ${r.closed}, Löcher ok: ${r.holes.filter(Boolean).length}/4; ungültig → „${r.badErr}“` });
      } catch (e) { res.push({ fall: 'Platinenhalter', ok: false, info: String(e.message || e) }); }
      // Trassenplaner: Beispielprojekt → Formteile, T-Stück, Ausweichung; IFC-Grundriss (falls Testdatei da)
      try {
        const ifcFile = path.join(FX, 'fzk-haus.ifc');
        const b64 = fs.existsSync(ifcFile) ? fs.readFileSync(ifcFile).toString('base64') : '';
        const r = await win.webContents.executeJavaScript(`(async () => {
          const M = await window.__extra.route();
          const b = M.bom(M.EXAMPLE);
          const q = (t) => b.lines.filter((l) => l.text.includes(t)).reduce((s, l) => s + l.qty, 0);
          let tooLong = '';
          try { M.insertBypass(M.EXAMPLE.routes[1], 1, { at: 5, dz: -0.3, length: 3, ramp: 0.2 }); } catch (e) { tooLong = e.message; }
          let ifc = null;
          if (${JSON.stringify(b64)}) {
            const I = await window.__extra.ifc(), P = await window.__extra.routePlans();
            const m = await I.loadIfc(Uint8Array.from(atob(${JSON.stringify(b64)}), (c) => c.charCodeAt(0)));
            const st = P.storeys(m), segs = P.ifcSection(m, st[0].base + 1), bb = P.bounds(segs);
            ifc = { storeys: st.length, segs: segs.length / 4, w: +(bb[2] - bb[0]).toFixed(2), h: +(bb[3] - bb[1]).toFixed(2), snap: P.snapIndex(segs)(0.03, -0.04, 0.2) };
            I.close(m);
          }
          return { tee: q('T-Stück'), fall: q('Fallbogen'), steig: q('Steigbogen'), bogen: q('Bogen 90° R'), winkel: q('Winkel 90°'), len: +M.routeLength(M.EXAMPLE.routes[0]).toFixed(2), tooLong, ifc };
        })()`);
        const ifcOk = !r.ifc || (r.ifc.storeys === 2 && r.ifc.w === 12 && r.ifc.h === 10 && Math.abs(r.ifc.snap[0]) < 1e-6);
        res.push({ fall: 'Trassenplaner: Formteile, T-Stück, Ausweichung, IFC-Grundriss', ok: r.tee === 1 && r.fall === 2 && r.steig === 2 && r.bogen === 1 && r.winkel === 1 && /braucht 8,40 m/.test(r.tooLong) && ifcOk,
          info: `${r.len} m, T ${r.tee}, Fall ${r.fall}, Steig ${r.steig}, Bogen ${r.bogen}, Winkel ${r.winkel}` + (r.ifc ? `; IFC ${r.ifc.storeys} Geschosse, ${r.ifc.segs} Wandlinien, ${r.ifc.w} × ${r.ifc.h} m` : '; IFC übersprungen') });
      } catch (e) { res.push({ fall: 'Trassenplaner', ok: false, info: String(e.message || e) }); }
      // Baustellen-Manager: Foto speichern (IndexedDB), PDF-Liste mit Plan, ZIP hin und zurück
      try {
        const r = await win.webContents.executeJavaScript(`(async () => {
          const S = await window.__extra.site(), R = await window.__extra.siteReport();
          const c = document.createElement('canvas'); c.width = 2400; c.height = 1600; const g = c.getContext('2d'); g.fillStyle = '#8a9'; g.fillRect(0, 0, 2400, 1600);
          const jpg = await new Promise((ok) => c.toBlob(ok, 'image/jpeg', 0.9));
          const ph = await S.storeImage(jpg, 'foto.jpg'), plan = await S.storeImage(jpg, 'plan.jpg', 2400);
          const site = S.newSite('Selbsttest Baustelle'); site.plan = { ...plan, name: 'plan.jpg' };
          site.items = [{ ...S.newItem(site, 'mangel'), title: 'Abschottung fehlt → EI 60', firm: 'Brandschutz AG', due: '2020-01-01', photos: [ph.id], pin: { x: 0.5, y: 0.5 } }];
          const pdf = await R.siteReport(site, { title: 'Mängelliste', items: site.items, photos: true, plan: true, filter: 'alle', author: 'Selbsttest' });
          const back = await S.importZip(await S.exportZip(site));
          const ok = !!(await S.getBlob(back.items[0].photos[0]));
          for (const id of [ph.id, plan.id]) await S.delBlob(id);
          return { w: ph.w, pdf: pdf.length, head: new TextDecoder().decode(pdf.slice(0, 5)), late: S.overdue(site.items[0]), back: back.items.length, ok };
        })()`);
        res.push({ fall: 'Baustellen-Manager: Foto, PDF-Liste mit Plan, ZIP', ok: r.w === 1600 && r.head === '%PDF-' && r.pdf > 20000 && r.late && r.back === 1 && r.ok, info: `Foto ${r.w} px, PDF ${Math.round(r.pdf / 1024)} KB, überfällig erkannt: ${r.late}, ZIP zurück: ${r.ok}` });
      } catch (e) { res.push({ fall: 'Baustellen-Manager', ok: false, info: String(e.message || e) }); }
      // KNX: DPT, ETS-Projekt (selbst gebaut), Tunnel zu einer simulierten KNX-IP-Schnittstelle
      try {
        const K = require('./knx.cjs');
        const srv = require('dgram').createSocket('udp4');
        let seqIn = 0;
        srv.on('message', (m, r) => {
          const svc = m.readUInt16BE(2), b = m.subarray(6);
          const reply = (s2, body) => srv.send(K.frame(s2, body), r.port, r.address);
          if (svc === 0x0205) reply(0x0206, Buffer.concat([Buffer.from([7, 0]), K.hpai('127.0.0.1', srv.address().port), Buffer.from([4, 4, 0x11, 0xfa])]));
          else if (svc === 0x0420) {
            reply(0x0421, Buffer.from([4, b[1], b[2], 0]));
            const cemi = Buffer.from(b.subarray(4)), ind = Buffer.from(cemi);
            ind[0] = 0x29; ind.writeUInt16BE(0x1101, 4); ind.writeUInt16BE(cemi.readUInt16BE(6) + 1, 6); // Aktor 1.1.1 meldet Status auf Adresse + 1
            setTimeout(() => reply(0x0420, Buffer.concat([Buffer.from([4, 7, seqIn++ & 0xff, 0]), ind])), 30);
          } else if (svc === 0x0209) reply(0x020a, Buffer.from([b[0], 0]));
        });
        await new Promise((ok) => srv.bind(0, '127.0.0.1', ok));
        const r = await win.webContents.executeJavaScript(`(async () => {
          const K = await window.__extra.knx();
          const JSZip = (await window.__extra.zip()).default;
          const z = new JSZip();
          z.file('P-0001/project.xml', '<KNX><Project><ProjectInformation Name="Testhaus"/></Project></KNX>');
          z.file('P-0001/0.xml', '<KNX><Project Id="P-0001"><Installations><Installation><Topology><Area Address="1"><Line Address="1"><DeviceInstance Id="d1" Address="5" Name="Schaltaktor"/></Line></Area></Topology>'
            + '<GroupAddresses><GroupRanges><GroupRange Name="Licht"><GroupRange Name="Wohnen"><GroupAddress Id="g1" Address="2048" Name="Wohnen Licht schalten" DatapointType="DPST-1-1"/><GroupAddress Id="g2" Address="2049" Name="Wohnen Licht Status" DatapointType="DPST-1-1"/><GroupAddress Id="g3" Address="2304" Name="Wohnen Temperatur" DatapointType="DPST-9-1"/></GroupRange></GroupRange></GroupRanges></GroupAddresses></Installation></Installations></Project></KNX>');
          const pr = await K.readKnxproj(await z.generateAsync({ type: 'blob' }), 'test.knxproj');
          const got = [];
          const off = window.opensuite.onKnxTelegram((t) => got.push(t));
          const st = await window.opensuite.knxConnect({ ip: '127.0.0.1', port: ${srv.address().port} });
          await window.opensuite.knxSend({ dst: '1/0/0', kind: 'write', data: K.encode('1.001', 1) });
          await window.opensuite.knxSend({ dst: '1/1/0', kind: 'write', data: K.encode('9.001', 21.5) });
          await new Promise((ok) => setTimeout(ok, 300));
          await window.opensuite.knxDisconnect(); off();
          return { name: pr.name, gas: pr.gas.map((g) => g.addr + ' ' + g.dpt).join(', '), dev: pr.devices[0]?.pa, widgets: pr.rooms.flatMap((r) => r.widgets.map((w) => w.kind)).join(','), connected: st.connected, pa: st.pa,
            got: got.map((t) => t.dst + '=' + K.fmtValue(t.dst === '1/0/1' ? '1.001' : '9.001', t.data)).join(', '), f16: K.f16dec(K.f16enc(-12.34)), pct: K.encode('5.001', 40)[0] };
        })()`);
        srv.close();
        res.push({ fall: 'KNX: ETS-Projekt, Datenpunkte, Tunnel (simulierte Schnittstelle)', ok: r.name === 'Testhaus' && r.gas === '1/0/0 1.001, 1/0/1 1.001, 1/1/0 9.001' && r.dev === '1.1.5' && /switch/.test(r.widgets) && r.connected && r.pa === '1.1.250' && r.got.includes('1/0/1=Ein') && r.got.includes('1/1/1=21,5 °C') && Math.abs(r.f16 + 12.34) < 0.02 && r.pct === 102,
          info: `${r.name}: ${r.gas}; Gerät ${r.dev}; Elemente ${r.widgets}; Tunnel als ${r.pa}, empfangen: ${r.got}` });
      } catch (e) { res.push({ fall: 'KNX', ok: false, info: String(e.message || e) }); }
      // DWG lesen (nur wenn eine Test-DWG vorhanden ist; fremde Pläne liegen nicht im Projekt)
      const dwgFile = process.env.OS_DWG || path.join(FX, 'plan-klein.dwg');
      if (fs.existsSync(dwgFile)) try {
        const b64 = fs.readFileSync(dwgFile).toString('base64');
        const r = await win.webContents.executeJavaScript(`(async () => {
          const cad = await window.__extra.cad(), t0 = performance.now();
          const d = await cad.dxfToDrawing(await cad.dwgToDxf(Uint8Array.from(atob(${JSON.stringify(b64)}), (c) => c.charCodeAt(0))));
          return { polys: d.polys.length, texte: d.texts.length, ms: Math.round(performance.now() - t0) };
        })()`);
        res.push({ fall: 'DWG lesen', ok: r.polys > 100 && r.texte > 10, info: `${path.basename(dwgFile)}: ${r.polys} Linienzüge, ${r.texte} Texte, ${r.ms} ms` });
      } catch (e) { res.push({ fall: 'DWG lesen', ok: false, info: String(e.message || e) }); }
      // Sitzung zusammenfassen (lokale KI); ohne geladenes Modell nur prüfen, dass llama.cpp dabei ist
      try {
        const li = await win.webContents.executeJavaScript('window.opensuite.llmInfo()');
        const txt = path.join(FX, 'sitzung.txt');
        if (!li.ok) res.push({ fall: 'KI: llama.cpp', ok: false, info: 'llama-server.exe fehlt' });
        else if (!li.have || !fs.existsSync(txt)) res.push({ fall: 'KI: llama.cpp vorhanden', ok: true, info: 'Modell nicht geladen, Zusammenfassung übersprungen' });
        else {
          const r = await win.webContents.executeJavaScript(`window.opensuite.llmSummarize(${JSON.stringify(fs.readFileSync(txt, 'utf8'))}, { context: 'Bausitzung' }).then((x) => x, (e) => ({ err: String(e.message || e) }))`);
          const t = r.text || '';
          res.push({ fall: 'KI: Sitzung zusammenfassen', ok: /## Pendenzen/.test(t) && /Huber/.test(t) && /Meier/.test(t) && /Technikraum/.test(t) && !/ß/.test(t),
            info: r.err || `${r.seconds} s auf ${r.device}, ${(t.match(/- \[ \]/g) || []).length} Pendenzen` });
        }
      } catch (e) { res.push({ fall: 'KI', ok: false, info: String(e.message || e) }); }
      // Datenrettung: Abbild nur lesend öffnen, Bootsektor lesen, Bereich auf anderes Ziel retten, Bericht
      try {
        const rd = fs.mkdtempSync(path.join(os.tmpdir(), 'opensuite-rc-'));
        const img = path.join(rd, 'disk.img'), dest = path.join(rd, 'ziel');
        fs.writeFileSync(img, require('zlib').gunzipSync(fs.readFileSync(path.join(__dirname, '..', 'tests', 'recover', 'images', 'disk-gpt.img.gz'))));
        fs.mkdirSync(dest);
        const before = require('crypto').createHash('sha256').update(fs.readFileSync(img)).digest('hex');
        const r = await win.webContents.executeJavaScript(`(async () => {
          const R = window.opensuite.recover, h = await R('openImage', { path: ${JSON.stringify(img)} });
          const boot = await R('read', { handle: h.handle, off: 1048576, len: 512 });
          const sig = boot[510] === 0x55 && boot[511] === 0xaa && new TextDecoder().decode(boot.slice(82, 87));
          const out = await R('recover', { handle: h.handle, dest: ${JSON.stringify(dest)}, job: 'st', files: [{ name: 'boot.bin', dir: 'Test', size: 512, runs: [[1048576, 512]], status: 'unchecked', notes: [] }] });
          await R('close', { handle: h.handle });
          return { size: h.size, sig, ok: out.ok === true, n: out.results && out.results[0].verified, root: out.root, err: out.errors };
        })()`);
        const after = require('crypto').createHash('sha256').update(fs.readFileSync(img)).digest('hex');
        const rep = r.root && fs.existsSync(path.join(r.root, 'Bericht.html')) && fs.statSync(path.join(r.root, 'Test', 'boot.bin')).size === 512;
        res.push({ fall: 'Datenrettung: Abbild lesen, auf anderes Ziel retten, Bericht', ok: r.sig === 'FAT32' && r.ok && r.n && rep && before === after, info: `${r.size} B, Bootsektor ${r.sig}, Quelle unverändert: ${before === after}${r.err ? ', ' + r.err.join(' ') : ''}` });
        fs.rmSync(rd, { recursive: true, force: true });
      } catch (e) { res.push({ fall: 'Datenrettung', ok: false, info: String(e.message || e) }); }
      // Daten sichern und wiederherstellen
      try {
        const bd = fs.mkdtempSync(path.join(os.tmpdir(), 'opensuite-bk-'));
        const r = await win.webContents.executeJavaScript(`(async () => { localStorage.setItem('selbsttest-marke', 'vorher'); const ls = JSON.stringify(Object.fromEntries(Object.keys(localStorage).map((k) => [k, localStorage.getItem(k)]))); const z = await window.opensuite.backupCreate(ls, { dir: ${JSON.stringify(bd)} }); localStorage.setItem('selbsttest-marke', 'nachher'); const back = JSON.parse(await window.opensuite.backupRestore(z)); localStorage.removeItem('selbsttest-marke'); return { zip: z, marke: back['selbsttest-marke'], keys: Object.keys(back).length }; })()`);
        res.push({ fall: 'Daten sichern und wiederherstellen', ok: fs.existsSync(r.zip) && r.marke === 'vorher' && r.keys > 1, info: `${path.basename(r.zip)}, ${r.keys} Einträge` });
        fs.rmSync(bd, { recursive: true, force: true });
      } catch (e) { res.push({ fall: 'Daten sichern', ok: false, info: String(e.message || e) }); }
      lux.window.close(); await new Promise((r) => setTimeout(r, 300));
      res.push({ fall: 'Fenster schliessen meldet sich ab', ok: !suite.running.has('lux') });
      for (const r of res) console.log(`${r.ok ? 'OK  ' : 'FEHL'} ${r.fall}${r.info ? ': ' + r.info : ''}`);
      const bad = res.filter((r) => !r.ok).length;
      console.log(`\n${res.length - bad} von ${res.length} bestanden`);
      code = bad ? 1 : 0;
    } catch (e) { console.log('Selbsttest abgebrochen:', e); }
    fs.rmSync(outDir, { recursive: true, force: true });
    app.exit(code);
  });
};
