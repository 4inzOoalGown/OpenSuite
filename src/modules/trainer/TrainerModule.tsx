// Prüfungstrainer (in Überarbeitung): adaptiv üben, Prüfung simulieren, Fehleranalyse und Lernfortschritt.
// Die Fragensammlung ist privat und wird vom Benutzer geladen (nicht in OpenSuite enthalten).
import { useEffect, useMemo, useRef, useState } from 'react';
import { Icon } from '../../suite/icons';
import { moduleSettings, setModuleSettings } from '../../suite/settings';
import { dropPack, grade, loadPackBlob, mastery, note, openPack, pick, savePackBlob, topicStats, type OpenPack, type PItem, type Progress } from './pack';

type Tab = 'ueben' | 'pruefung' | 'auswertung';
interface Saved { progress: Progress; pos: string[]; kind: 'schriftlich' | 'muendlich' | 'alle'; sessions: { t: number; n: number; s: number }[] }

export default function TrainerModule() {
  const saved = moduleSettings<Saved>('trainer', { progress: {}, pos: [], kind: 'schriftlich', sessions: [] });
  const [op, setOp] = useState<OpenPack | null>(null);
  const [loading, setLoading] = useState(true);
  const [err, setErr] = useState('');
  const [progress, setProgress] = useState<Progress>(saved.progress);
  const [pos, setPos] = useState<string[]>(saved.pos);
  const [kind, setKind] = useState<Saved['kind']>(saved.kind);
  const [sessions, setSessions] = useState(saved.sessions);
  const [tab, setTab] = useState<Tab>('ueben');
  const fileRef = useRef<HTMLInputElement>(null);
  useEffect(() => { setModuleSettings<Saved>('trainer', { progress, pos, kind, sessions }); }, [progress, pos, kind, sessions]);
  useEffect(() => { loadPackBlob().then(async (b) => { if (b) setOp(await openPack(b)); }).catch((e) => setErr(String(e.message || e))).finally(() => setLoading(false)); }, []);

  async function load(f?: File) {
    if (!f) return;
    setErr(''); setLoading(true);
    try { const o = await openPack(f); await savePackBlob(f); setOp(o); if (!pos.length) setPos(o.pack.positions.filter((p) => p.id.startsWith('P')).map((p) => p.id)); }
    catch (e: any) { setErr(String(e.message || e)); }
    setLoading(false);
  }
  const items = useMemo(() => (op?.pack.items || []).filter((i) => (!pos.length || pos.includes(i.pos)) && (kind === 'alle' || i.kind === kind)), [op, pos, kind]);
  const record = (id: string, s: number) => {
    setProgress((p) => grade(p, id, s));
    const day = new Date(); day.setHours(0, 0, 0, 0);
    setSessions((ss) => { const last = ss[ss.length - 1]; return last && last.t === +day ? [...ss.slice(0, -1), { t: +day, n: last.n + 1, s: last.s + s }] : [...ss, { t: +day, n: 1, s }].slice(-365); });
  };

  if (loading) return <div className="card"><p className="muted">Lade Fragensammlung …</p></div>;
  if (!op) return (
    <div className="card tn-empty">
      <h3>Prüfungstrainer <span className="tn-beta">in Überarbeitung</span></h3>
      <p>Der Trainer übt Prüfungsaufgaben adaptiv: schwache Themen kommen öfter, gekonnte seltener. Dazu gibt es eine Prüfungssimulation mit Zeit und Note sowie eine Fehleranalyse pro Thema.</p>
      <p className="hint">Die Fragen sind nicht in OpenSuite enthalten (Urheberrecht). Lade deine private Fragensammlung (ZIP). Sie bleibt nur auf diesem Gerät.</p>
      <div className="row"><button className="btn pri" onClick={() => fileRef.current?.click()}>Fragensammlung laden …</button></div>
      {err && <p className="bad">{err}</p>}
      <input ref={fileRef} type="file" hidden accept=".zip" onChange={(e) => { load(e.target.files?.[0]); e.target.value = ''; }} />
    </div>);

  const P = op.pack;
  return (
    <div className="tn">
      <div className="card tn-bar">
        <div className="seg">{(['ueben', 'pruefung', 'auswertung'] as Tab[]).map((t) => <button key={t} className={tab === t ? 'on' : ''} onClick={() => setTab(t)}>{{ ueben: 'Üben', pruefung: 'Prüfung simulieren', auswertung: 'Auswertung' }[t]}</button>)}</div>
        <span className="tn-beta">in Überarbeitung</span>
        <span className="grow" />
        <span className="muted tn-small">{P.title} · {P.items.length} Einträge</span>
        <button className="btn sm ghost" onClick={() => fileRef.current?.click()}>Andere Sammlung …</button>
        <button className="btn sm ghost" onClick={async () => { await dropPack(); setOp(null); }}>Entfernen</button>
        <input ref={fileRef} type="file" hidden accept=".zip" onChange={(e) => { load(e.target.files?.[0]); e.target.value = ''; }} />
      </div>
      {tab !== 'pruefung' && (
        <div className="card tn-filter">
          {P.positions.map((p) => <label key={p.id} className="chk"><input type="checkbox" checked={pos.includes(p.id)} onChange={(e) => setPos(e.target.checked ? [...pos, p.id] : pos.filter((x) => x !== p.id))} /> {p.name}</label>)}
          <span className="grow" />
          <select value={kind} onChange={(e) => setKind(e.target.value as Saved['kind'])}><option value="schriftlich">schriftlich</option><option value="muendlich">mündlich</option><option value="alle">beides</option></select>
        </div>)}
      {err && <p className="bad">{err}</p>}
      {tab === 'ueben' && <Practice op={op} items={items} progress={progress} record={record} />}
      {tab === 'pruefung' && <Exam op={op} record={record} />}
      {tab === 'auswertung' && <Stats op={op} items={items} progress={progress} sessions={sessions} reset={() => { setProgress({}); setSessions([]); }} />}
    </div>
  );
}

function Imgs({ op, paths, alt }: { op: OpenPack; paths: string[]; alt: string }) {
  const [urls, setUrls] = useState<string[]>([]);
  useEffect(() => { let stop = false; Promise.all(paths.map(op.img)).then((u) => !stop && setUrls(u)); return () => { stop = true; }; }, [paths.join('|')]);
  return <div className="tn-imgs">{urls.map((u, i) => (u ? <img key={i} src={u} alt={alt} /> : null))}</div>;
}

function Card({ op, it, onGrade, reveal: rev0 = false }: { op: OpenPack; it: PItem; onGrade?: (s: number) => void; reveal?: boolean }) {
  const [reveal, setReveal] = useState(rev0);
  const [pts, setPts] = useState(it.points);
  useEffect(() => { setReveal(rev0); setPts(it.points); }, [it.id]);
  const posName = op.pack.positions.find((p) => p.id === it.pos)?.name || it.pos;
  return (
    <div className="card tn-card">
      <div className="tn-head">
        <b>{it.kind === 'muendlich' ? 'Mündlich' : `Aufgabe ${it.nr}`}: {it.topic}</b>
        <span className="muted tn-small">{posName} · {it.series}{it.lz ? ` · LZ ${it.lz}` : ''}{it.points ? ` · ${String(it.points).replace('.', ',')} P.` : ''}</span>
      </div>
      {it.kind === 'muendlich' && !reveal && <p className="hint">Erkläre das Thema laut oder schriftlich, als wärst du im Fachgespräch. Dann die Stichworte aus dem Protokoll ansehen.</p>}
      {it.qImgs.length > 0 && <Imgs op={op} paths={it.qImgs} alt="Aufgabe" />}
      {!reveal ? <div className="row"><button className="btn pri" onClick={() => setReveal(true)}>{it.kind === 'muendlich' ? 'Stichworte zeigen' : 'Lösung zeigen'}</button></div> : (<>
        <div className="tn-sol"><span className="tn-lab">{it.kind === 'muendlich' ? 'Stichworte / erwartete Inhalte' : 'Lösung (Expertenvorlage)'}</span><Imgs op={op} paths={it.aImgs} alt="Lösung" /></div>
        {onGrade && (it.points > 0 ? (
          <div className="tn-grade">
            <span>Deine Punkte:</span>
            <input type="range" min={0} max={it.points} step={0.5} value={pts} onChange={(e) => setPts(+e.target.value)} />
            <b>{String(pts).replace('.', ',')} / {String(it.points).replace('.', ',')}</b>
            <button className="btn pri" onClick={() => onGrade(pts / it.points)}>Weiter</button>
          </div>) : (
          <div className="tn-grade"><span>Wie gut konntest du es?</span>
            <button className="btn" onClick={() => onGrade(0)}>Kaum</button><button className="btn" onClick={() => onGrade(0.5)}>Teilweise</button><button className="btn pri" onClick={() => onGrade(1)}>Gut</button></div>))}
      </>)}
    </div>
  );
}

function Practice({ op, items, progress, record }: { op: OpenPack; items: PItem[]; progress: Progress; record: (id: string, s: number) => void }) {
  const [cur, setCur] = useState<PItem | null>(null);
  const last = useRef<string[]>([]);
  const [done, setDone] = useState({ n: 0, s: 0 });
  useEffect(() => { setCur(pick(items, progress, last.current)); }, [items.length]);
  if (!items.length) return <div className="card"><p className="muted">Keine Aufgaben in dieser Auswahl. Oben Positionen ankreuzen.</p></div>;
  if (!cur) return null;
  const m = mastery(progress[cur.id]);
  return (<>
    <p className="muted tn-small" style={{ margin: '0 4px' }}>Heute {done.n} geübt{done.n ? `, Schnitt ${Math.round((done.s / done.n) * 100)} %` : ''} · diese Aufgabe: {m == null ? 'neu' : `bisher ${Math.round(m * 100)} %, Fach ${progress[cur.id].box}/5`}</p>
    <Card op={op} it={cur} onGrade={(s) => { record(cur.id, s); setDone((d) => ({ n: d.n + 1, s: d.s + s })); last.current = [cur.id, ...last.current].slice(0, 6); setCur(pick(items, { ...progress, [cur.id]: { ...(progress[cur.id] || { box: 0, seen: 0, hist: [] }), box: s >= 0.9 ? Math.min(5, (progress[cur.id]?.box ?? 0) + 1) : 0 } }, last.current)); }} />
  </>);
}

function Exam({ op, record }: { op: OpenPack; record: (id: string, s: number) => void }) {
  const P = op.pack;
  const combos = useMemo(() => { const s = new Set<string>(); P.items.filter((i) => i.kind === 'schriftlich').forEach((i) => s.add(i.series + '|' + i.pos)); return [...s].sort(); }, [P]);
  const [sel, setSel] = useState(combos[0] || '');
  const [phase, setPhase] = useState<'start' | 'run' | 'korr' | 'end'>('start');
  const [start, setStart] = useState(0);
  const [now, setNow] = useState(Date.now());
  const [i, setI] = useState(0);
  const [scores, setScores] = useState<number[]>([]);
  const [series, posId] = sel.split('|');
  const list = useMemo(() => P.items.filter((x) => x.kind === 'schriftlich' && x.series === series && x.pos === posId).sort((a, b) => a.nr - b.nr), [sel]);
  const meta = P.positions.find((p) => p.id === posId);
  const max = list.reduce((s, x) => s + x.points, 0);
  useEffect(() => { if (phase !== 'run') return; const t = setInterval(() => setNow(Date.now()), 1000); return () => clearInterval(t); }, [phase]);
  const left = Math.max(0, (meta?.minutes || 60) * 60 - Math.floor((now - start) / 1000));
  const mmss = `${Math.floor(left / 60)}:${String(left % 60).padStart(2, '0')}`;
  if (phase === 'start') return (
    <div className="card tn-card">
      <h3>Prüfung simulieren</h3>
      <p>Wie im QV: alle Aufgaben einer Position nacheinander, mit Zeitlimit. Löse auf Papier (NIN erlaubt), danach korrigierst du mit der Expertenvorlage und bekommst die Note.</p>
      <label className="fld" style={{ maxWidth: 420 }}><span>Serie und Position</span><select value={sel} onChange={(e) => setSel(e.target.value)}>{combos.map((c) => { const [s, p] = c.split('|'); return <option key={c} value={c}>{s} – {P.positions.find((x) => x.id === p)?.name || p}</option>; })}</select></label>
      <p className="hint">{list.length} Aufgaben · {String(max).replace('.', ',')} Punkte · {meta?.minutes || '–'} Minuten</p>
      <div className="row"><button className="btn pri" disabled={!list.length} onClick={() => { setPhase('run'); setStart(Date.now()); setNow(Date.now()); setI(0); setScores([]); }}>Start</button></div>
    </div>);
  if (phase === 'run') return (<>
    <div className="card tn-bar"><b className={left < 300 ? 'bad' : ''}>⏱ {mmss}</b><span className="muted tn-small">Aufgabe {i + 1} von {list.length}</span><span className="grow" />
      <button className="btn sm" disabled={!i} onClick={() => setI(i - 1)}>Zurück</button><button className="btn sm" disabled={i >= list.length - 1} onClick={() => setI(i + 1)}>Weiter</button>
      <button className="btn sm pri" onClick={() => { setPhase('korr'); setI(0); }}>Abgeben und korrigieren</button></div>
    <div className="card tn-card"><div className="tn-head"><b>Aufgabe {list[i].nr}: {list[i].topic}</b><span className="muted tn-small">{String(list[i].points).replace('.', ',')} P.</span></div><Imgs op={op} paths={list[i].qImgs} alt="Aufgabe" /></div>
  </>);
  if (phase === 'korr') return (<>
    <div className="card tn-bar"><b>Korrektur</b><span className="muted tn-small">Aufgabe {i + 1} von {list.length} · bisher {String(scores.reduce((s, x, k) => s + x * list[k].points, 0)).replace('.', ',')} P.</span></div>
    <Card op={op} it={list[i]} reveal onGrade={(s) => { record(list[i].id, s); const n = [...scores, s]; setScores(n); if (i + 1 >= list.length) setPhase('end'); else setI(i + 1); }} />
  </>);
  const got = scores.reduce((s, x, k) => s + x * list[k].points, 0);
  return (
    <div className="card tn-card">
      <h3>Resultat: Note {String(note(got, max)).replace('.', ',')}</h3>
      <p>{String(Math.round(got * 2) / 2).replace('.', ',')} von {String(max).replace('.', ',')} Punkten · Zeit {Math.round((now - start) / 60000)} min</p>
      <table className="tn-table"><thead><tr><th>Nr</th><th>Thema</th><th>Punkte</th></tr></thead>
        <tbody>{list.map((x, k) => <tr key={x.id} className={scores[k] < 0.5 ? 'bad' : ''}><td>{x.nr}</td><td>{x.topic}</td><td>{String(Math.round(scores[k] * x.points * 2) / 2).replace('.', ',')} / {String(x.points).replace('.', ',')}</td></tr>)}</tbody></table>
      <div className="row"><button className="btn pri" onClick={() => setPhase('start')}>Nochmals</button></div>
    </div>);
}

function Stats({ op, items, progress, sessions, reset }: { op: OpenPack; items: PItem[]; progress: Progress; sessions: { t: number; n: number; s: number }[]; reset: () => void }) {
  const stats = useMemo(() => topicStats(items, progress), [items, progress]);
  const seen = items.filter((i) => progress[i.id]).length;
  const boxes = [0, 1, 2, 3, 4, 5].map((b) => items.filter((i) => (progress[i.id]?.box ?? -1) === b).length);
  const last = sessions.slice(-30), maxN = Math.max(1, ...last.map((s) => s.n));
  const posName = (id: string) => op.pack.positions.find((p) => p.id === id)?.name || id;
  return (
    <div className="tn-stats">
      <div className="card tn-card">
        <h3>Lernfortschritt</h3>
        <p className="tn-small">{seen} von {items.length} Aufgaben geübt · {boxes[5] + boxes[4]} sicher (Fach 4–5)</p>
        <div className="tn-boxes">{boxes.map((n, b) => <div key={b}><i style={{ height: `${items.length ? (n / items.length) * 100 : 0}%` }} /><span>{n}</span><small>Fach {b}</small></div>)}</div>
        <h3 style={{ marginTop: 14 }}>Letzte Tage</h3>
        {last.length ? <div className="tn-days">{last.map((s) => <div key={s.t} title={`${new Date(s.t).toLocaleDateString('de-CH')}: ${s.n} Aufgaben, ${Math.round((s.s / s.n) * 100)} %`}><i style={{ height: `${(s.n / maxN) * 100}%`, background: `color-mix(in srgb, var(--ok) ${Math.round((s.s / s.n) * 100)}%, var(--bad))` }} /></div>)}</div> : <p className="muted">Noch nicht geübt.</p>}
        <p className="hint">Höhe = Anzahl Aufgaben, Farbe = Trefferquote (grün gut, rot schwach).</p>
        <button className="btn sm ghost" onClick={() => { if (confirm('Lernstand wirklich zurücksetzen?')) reset(); }}>Lernstand zurücksetzen</button>
      </div>
      <div className="card tn-card">
        <h3>Fehleranalyse nach Thema</h3>
        <table className="tn-table">
          <thead><tr><th>Thema</th><th>Position</th><th>LZ</th><th>Aufgaben</th><th>Stand</th></tr></thead>
          <tbody>{stats.map((t) => (
            <tr key={t.key}><td>{t.topic}</td><td className="muted">{posName(t.pos).replace(/^Pos\. (\d).*/, 'Pos. $1')}</td><td className="muted">{t.lz}</td><td>{t.n}</td>
              <td>{t.avg == null ? <span className="muted">neu</span> : <span className="tn-bar2"><i style={{ width: `${Math.round(t.avg * 100)}%`, background: t.avg < 0.5 ? 'var(--bad)' : t.avg < 0.8 ? 'var(--warn)' : 'var(--ok)' }} /><b>{Math.round(t.avg * 100)} %</b></span>}</td></tr>))}
          </tbody>
        </table>
      </div>
    </div>
  );
}
