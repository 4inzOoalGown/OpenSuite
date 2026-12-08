// OpenFile: Verlauf der Dateioperationen und Rückgängig
const fs = require('fs');
const fsp = fs.promises;
const path = require('path');
const { FmError, errText } = require('./safe.cjs');

class History {
  constructor(file, emit) {
    this.file = file; this.emit = emit; this.items = []; this.seq = 0;
    try {
      const lines = fs.readFileSync(file, 'utf8').split('\n').filter(Boolean).slice(-500);
      this.items = lines.map((l) => { try { return JSON.parse(l); } catch { return null; } }).filter(Boolean);
      this.seq = this.items.reduce((a, x) => Math.max(a, x.n || 0), 0);
    } catch { /* noch kein Verlauf */ }
  }
  add(e) {
    const item = { n: ++this.seq, date: new Date().toISOString(), undone: false, ...e };
    this.items.push(item);
    if (this.items.length > 500) this.items = this.items.slice(-500);
    this.save();
    this.emit?.({ type: 'history', item });
    return item;
  }
  save() {
    if (this.timer) return;
    this.timer = setTimeout(() => { this.timer = null; this.flush(); }, 300);
    this.timer.unref?.();
  }
  flush() {
    clearTimeout(this.timer); this.timer = null;
    const text = this.items.map((x) => JSON.stringify(x)).join('\n') + '\n';
    this.writing = (this.writing || Promise.resolve()).then(async () => {
      try { await fsp.mkdir(path.dirname(this.file), { recursive: true }); await fsp.writeFile(this.file + '.tmp', text); await fsp.rename(this.file + '.tmp', this.file); }
      catch { /* Verlauf nur im Speicher */ }
    });
    return this.writing;
  }
  list() { return [...this.items].reverse(); }
  clear() { this.items = []; this.save(); }
  lastUndoable() { return [...this.items].reverse().find((x) => x.undo && !x.undone) || null; }

  async undo(n, shell) {
    const item = n ? this.items.find((x) => x.n === n) : this.lastUndoable();
    if (!item) throw new FmError('Nichts zum Rückgängigmachen');
    if (!item.undo) throw new FmError(item.note || 'Diese Operation lässt sich nicht rückgängig machen');
    if (item.undone) throw new FmError('Wurde schon rückgängig gemacht');
    const u = item.undo, errors = [];
    let done = 0;
    if (u.type === 'trash') {
      for (const p of u.paths) { try { await fsp.lstat(p); await shell.trashItem(p); done++; } catch (e) { errors.push(errText(e, p)); } }
    } else if (u.type === 'move-back' || u.type === 'rename-back') {
      for (const pr of [...u.pairs].reverse()) {
        try {
          await fsp.lstat(pr.to);
          try { await fsp.lstat(pr.from); errors.push(`„${path.basename(pr.from)}“ gibt es am alten Ort wieder, nicht überschrieben`); continue; } catch { /* frei */ }
          await fsp.mkdir(path.dirname(pr.from), { recursive: true });
          try { await fsp.rename(pr.to, pr.from); }
          catch (e) { if (e.code !== 'EXDEV') throw e; const { copyTree, removeTree } = require('./queue.cjs'); const ctx = { check() {}, add() {}, cur() {}, error(p, er) { throw er; }, signal: new AbortController().signal, conflict: async () => 'skip' }; await copyTree(pr.to, pr.from, ctx, { policy: 'skip', verify: true }, null); await removeTree(pr.to); }
          done++;
        } catch (e) { errors.push(errText(e, pr.to)); }
      }
    } else if (u.type === 'remove-created') {
      for (const p of u.paths) {
        try {
          const st = await fsp.lstat(p);
          if (st.isDirectory() ? (await fsp.readdir(p)).length > 0 : st.size > 0) await shell.trashItem(p); else await fsp.rm(p, { recursive: false, force: true }).catch(async () => fsp.rmdir(p));
          done++;
        } catch (e) { errors.push(errText(e, p)); }
      }
    }
    if (done > 0 || !errors.length) item.undone = true;
    this.save();
    this.emit?.({ type: 'history-changed' });
    return { done, errors, title: item.title };
  }
}

module.exports = { History };
