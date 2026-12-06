import { useEffect, useRef, useState } from 'react';
import { Icon } from '../../suite/icons';
import { desktop } from '../../suite/platform';
import { getSettings, moduleSettings, setModuleSettings, setSettings } from '../../suite/settings';
import { saveBlob } from '../shared/save';

const err = (e: any) => String(e?.message || e).replace(/^Error invoking remote method '[^']+': (Error: )?/, '');
const mmss = (s: number) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, '0')}`;

/** Protokoll aus dem erkannten Text: Zusammenfassung, Beschlüsse, Pendenzen (lokale KI) */
function Summary({ text }: { text: string }) {
  const [info, setInfo] = useState<{ ok: boolean; have: boolean; mb: number; label: string } | null>(null);
  const [busy, setBusy] = useState<{ stage: string; pct: number } | null>(null);
  const [out, setOut] = useState('');
  const [ctx, setCtx] = useState('');
  const [msg, setMsg] = useState('');
  const [open, setOpen] = useState(false);
  const load = () => desktop!.llmInfo().then(setInfo);
  useEffect(() => { load(); return desktop!.onLlmProgress((p) => { setBusy({ stage: p.stage, pct: p.pct }); if (p.partial) setOut(p.partial); }); }, []);
  if (!info?.ok) return null;
  async function run() {
    setMsg(''); setOut(''); setOpen(true); setBusy({ stage: 'KI startet …', pct: -1 });
    try { const r = await desktop!.llmSummarize(text, { context: ctx.trim() || undefined }); setOut(r.text); setMsg(`Fertig in ${r.seconds} s (${r.device}${r.parts > 1 ? `, ${r.parts} Teile` : ''}). Bitte prüfen: Die KI kann sich irren.`); }
    catch (e) { setMsg(err(e)); } finally { setBusy(null); }
  }
  function toNote() {
    const s = getSettings(), notes = ((s.modules.notes as any)?.notes || []) as any[];
    const n = { id: Math.random().toString(36).slice(2, 10), title: `Protokoll ${new Date().toLocaleDateString('de-CH')}${ctx.trim() ? ' – ' + ctx.trim().slice(0, 40) : ''}`, body: out, pinned: false, color: '#6fa3ff', updated: new Date().toISOString() };
    setSettings({ modules: { ...s.modules, notes: { notes: [n, ...notes] } } });
    setMsg('Als Notiz gespeichert (Programm „Notizen“). Die Pendenzen sind dort abhakbar.');
  }
  return (
    <div className="speech-sum">
      <div className="row" style={{ justifySelf: 'stretch' }}>
        <h3 style={{ margin: 0 }}>Protokoll (KI)</h3>
        {info.have ? <>
          <input style={{ flex: 1, minWidth: 120 }} value={ctx} placeholder="Worum ging es? z. B. Bausitzung MFH Seestrasse (optional)" onChange={(e) => setCtx(e.target.value)} />
          <button className="btn sm pri" disabled={!text.trim() || !!busy} onClick={run}>Zusammenfassen</button>
          {out && !busy && <button className="btn sm ghost" onClick={() => setOpen(!open)}>{open ? 'Einklappen' : 'Zeigen'}</button>}
        </> : <>
          <button className="btn sm" disabled={!!busy} onClick={async () => { setMsg(''); setBusy({ stage: 'KI-Modell laden', pct: 0 }); try { await desktop!.llmDownload(); await load(); setMsg('KI-Modell geladen.'); } catch (e) { setMsg(err(e)); } finally { setBusy(null); } }}>KI-Modell laden ({(info.mb / 1024).toFixed(1)} GB)</button>
          <small className="muted">einmalig, landet in Daten/Werkzeuge; braucht beim Zusammenfassen rund 4 GB Arbeitsspeicher</small>
        </>}
      </div>
      {busy && <div className="scan-prog"><b style={{ fontSize: 13 }}>{busy.stage}</b><div className="prog"><div style={{ width: busy.pct >= 0 ? `${Math.max(3, busy.pct * 100)}%` : '100%', opacity: busy.pct >= 0 ? 1 : 0.4 }} /></div><button className="btn sm" onClick={() => desktop!.llmCancel()}>Abbrechen</button></div>}
      {open && out && <>
        <textarea className="notes-text sum-text" value={out} onChange={(e) => setOut(e.target.value)} />
        {!busy && <div className="row">
          <button className="btn sm" onClick={() => { navigator.clipboard.writeText(out); setMsg('Kopiert.'); }}>Kopieren</button>
          <button className="btn sm" onClick={toNote}>Als Notiz</button>
          <button className="btn sm" onClick={async () => setMsg(await saveBlob(new Blob([out.replace(/\n/g, '\r\n') + '\r\n'], { type: 'text/markdown' }), `Protokoll ${new Date().toISOString().slice(0, 10)}.md`))}><Icon name="download" />Speichern</button>
        </div>}
      </>}
      {msg && <p className="hint" style={{ margin: 0 }}>{msg}</p>}
      {!info.have && !busy && <p className="hint" style={{ margin: 0 }}>Macht aus einer Sitzungsaufnahme ein Protokoll mit Zusammenfassung, Beschlüssen und Pendenzen. Läuft komplett auf diesem PC ({info.label}).</p>}
    </div>
  );
}

export default function SpeechModule() {
  const saved = moduleSettings<{ model: string; lang: string; prompt: string }>('speech', { model: 'ggml-small-q5_1.bin', lang: 'de', prompt: '' });
  const [opt, setOpt] = useState(saved);
  const [models, setModels] = useState<{ file: string; label: string; mb: number; have: boolean }[]>([]);
  const [ok, setOk] = useState<boolean | null>(null);
  const [rec, setRec] = useState<{ t: number; level: number } | null>(null);
  const [busy, setBusy] = useState<{ stage: string; pct: number } | null>(null);
  const [text, setText] = useState('');
  const [srt, setSrt] = useState('');
  const [msg, setMsg] = useState('');
  const [over, setOver] = useState(false);
  const mr = useRef<{ rec: MediaRecorder; chunks: Blob[]; stream: MediaStream; ctx: AudioContext; timer: number; start: number } | null>(null);
  useEffect(() => { setModuleSettings('speech', opt); }, [opt]);
  const loadModels = () => desktop?.speechModels().then((r) => { setOk(r.ok); setModels(r.models); });
  useEffect(() => { loadModels(); return desktop?.onSpeechProgress(setBusy); }, []);

  if (!desktop) return <div className="card" style={{ padding: 20 }}><p className="muted" style={{ margin: 0 }}>Sprache zu Text braucht die Desktop-App (die Erkennung läuft offline auf dem PC).</p></div>;

  async function transcribe(input: { path?: string; data?: Uint8Array; ext?: string }, label: string) {
    setMsg(''); setBusy({ stage: 'Start', pct: -1 });
    const t0 = Date.now();
    try {
      const r = await desktop!.speechRun({ model: opt.model, lang: opt.lang, prompt: opt.prompt || undefined, ...input });
      setText((x) => (x ? x + '\n\n' : '') + r.text); setSrt(r.srt);
      setMsg(`${label}: ${mmss(r.seconds)} Audio in ${Math.round((Date.now() - t0) / 1000)} s erkannt (${r.model.replace(/^ggml-|\.bin$/g, '')}).`);
    } catch (e) { setMsg(err(e)); } finally { setBusy(null); }
  }
  async function startRec() {
    try {
      const stream = await navigator.mediaDevices.getUserMedia({ audio: { echoCancellation: true, noiseSuppression: true } });
      const ctx = new AudioContext(), an = ctx.createAnalyser(); ctx.createMediaStreamSource(stream).connect(an); an.fftSize = 512;
      const data = new Uint8Array(an.fftSize), rec2 = new MediaRecorder(stream, { mimeType: 'audio/webm;codecs=opus' }), chunks: Blob[] = [];
      rec2.ondataavailable = (e) => chunks.push(e.data);
      const start = Date.now();
      const timer = window.setInterval(() => { an.getByteTimeDomainData(data); let m = 0; for (const v of data) m = Math.max(m, Math.abs(v - 128)); setRec({ t: (Date.now() - start) / 1000, level: m / 128 }); }, 100);
      rec2.start(1000); mr.current = { rec: rec2, chunks, stream, ctx, timer, start }; setRec({ t: 0, level: 0 });
    } catch (e) { setMsg('Mikrofon: ' + err(e)); }
  }
  async function stopRec(run: boolean) {
    const m = mr.current; if (!m) return;
    await new Promise<void>((r) => { m.rec.onstop = () => r(); m.rec.stop(); });
    clearInterval(m.timer); m.stream.getTracks().forEach((t) => t.stop()); m.ctx.close(); mr.current = null; setRec(null);
    if (run) transcribe({ data: new Uint8Array(await new Blob(m.chunks).arrayBuffer()), ext: 'webm' }, 'Aufnahme');
  }
  async function file(f?: File) {
    if (!f) return;
    const p = desktop!.pathForFile(f);
    transcribe(p ? { path: p } : { data: new Uint8Array(await f.arrayBuffer()), ext: f.name.split('.').pop() }, f.name);
  }
  function toNote() {
    const s = getSettings(), notes = ((s.modules.notes as any)?.notes || []) as any[];
    const n = { id: Math.random().toString(36).slice(2, 10), title: `Diktat ${new Date().toLocaleString('de-CH', { dateStyle: 'short', timeStyle: 'short' })}`, body: text, pinned: false, color: '', updated: new Date().toISOString() };
    setSettings({ modules: { ...s.modules, notes: { notes: [n, ...notes] } } });
    setMsg('Als neue Notiz gespeichert (Programm „Notizen“).');
  }
  const big = models.find((m) => m.file === 'ggml-large-v3-turbo-q5_0.bin');

  return (
    <div className="speech">
      <section className="card speech-in">
        {ok === false && <p className="bad">whisper.cpp fehlt in dieser Version.</p>}
        <div className="speech-rec">
          {!rec ? <button className="rec-btn" disabled={!!busy || ok === false} onClick={startRec} title="Aufnahme starten"><Icon name="mic" /></button>
            : <button className="rec-btn on" onClick={() => stopRec(true)} title="Stopp und erkennen"><span className="sq" /></button>}
          <div>
            <b>{rec ? `Aufnahme ${mmss(rec.t)}` : 'Diktieren'}</b>
            <p className="muted" style={{ margin: 0, fontSize: 12.5 }}>{rec ? 'Nochmals klicken: Stopp, dann wird der Text erkannt.' : 'Klicken, sprechen, nochmals klicken.'}</p>
            {rec && <div className="prog" style={{ marginTop: 6 }}><div style={{ width: `${Math.min(100, rec.level * 160)}%`, transition: 'width .1s' }} /></div>}
            {rec && <button className="btn sm ghost" onClick={() => stopRec(false)}>Verwerfen</button>}
          </div>
        </div>
        <div className={'drop' + (over ? ' over' : '')} onDragOver={(e) => { e.preventDefault(); setOver(true); }} onDragLeave={() => setOver(false)} onDrop={(e) => { e.preventDefault(); setOver(false); file(e.dataTransfer.files[0]); }}
          onClick={() => (document.getElementById('speech-file') as HTMLInputElement).click()}>
          <b>Audio oder Video hierher ziehen</b><p>MP3, M4A, WAV, OGG, MP4, Teams-Aufnahme … beliebig lang</p>
          <input id="speech-file" type="file" hidden accept="audio/*,video/*,.m4a,.mp3,.wav,.ogg,.opus,.mp4,.mkv,.webm" onChange={(e) => { file(e.target.files?.[0]); e.target.value = ''; }} />
        </div>
        <div className="g2">
          <label className="fld"><span>Erkennung</span><select value={opt.model} onChange={(e) => setOpt({ ...opt, model: e.target.value })}>{models.map((m) => <option key={m.file} value={m.file} disabled={!m.have}>{m.label}{m.have ? '' : ' – nicht geladen'}</option>)}</select></label>
          <label className="fld"><span>Sprache</span><select value={opt.lang} onChange={(e) => setOpt({ ...opt, lang: e.target.value })}><option value="de">Deutsch</option><option value="auto">Automatisch</option><option value="en">Englisch</option><option value="fr">Französisch</option><option value="it">Italienisch</option></select></label>
        </div>
        {big && !big.have && <div className="row"><button className="btn sm" disabled={!!busy} onClick={async () => { setBusy({ stage: 'Modell laden', pct: 0 }); try { await desktop!.speechDownload(big.file); await loadModels(); setOpt({ ...opt, model: big.file }); setMsg('Genaues Modell geladen.'); } catch (e) { setMsg(err(e)); } finally { setBusy(null); } }}>Genaueres Modell nachladen ({big.mb} MB)</button><small className="muted">landet in Daten/Werkzeuge, ohne Admin-Rechte</small></div>}
        <label className="fld"><span>Fachbegriffe (hilft der Erkennung, optional)</span><input value={opt.prompt} placeholder="z. B. Fehlerstromschutzschalter, Schütz, Verteiler, NIV, SiNa" onChange={(e) => setOpt({ ...opt, prompt: e.target.value })} /></label>
        {busy && <div className="scan-prog"><b style={{ fontSize: 13 }}>{busy.stage}</b><div className="prog"><div style={{ width: busy.pct >= 0 ? `${Math.max(3, busy.pct * 100)}%` : '100%', opacity: busy.pct >= 0 ? 1 : 0.4 }} /></div><button className="btn sm" onClick={() => desktop!.speechCancel()}>Abbrechen</button></div>}
        <p className="hint" style={{ margin: 0 }}>Läuft komplett auf diesem PC (whisper.cpp), nichts geht ins Internet. Schweizerdeutsch wird in Hochdeutsch umgesetzt, Dialekt klappt nur teilweise. Gespräche nur mit Einverständnis aller aufnehmen.</p>
      </section>
      <section className="card speech-out">
        <div className="row" style={{ justifyContent: 'space-between' }}><h3>Text</h3>
          <div className="row">
            <button className="btn sm" disabled={!text} onClick={() => { navigator.clipboard.writeText(text); setMsg('Kopiert.'); }}>Kopieren</button>
            <button className="btn sm" disabled={!text} onClick={toNote}>Als Notiz</button>
            <button className="btn sm" disabled={!text} onClick={async () => setMsg(await saveBlob(new Blob([text + '\r\n'], { type: 'text/plain' }), `Text ${new Date().toISOString().slice(0, 10)}.txt`))}><Icon name="download" />TXT</button>
            <button className="btn sm" disabled={!srt} onClick={async () => setMsg(await saveBlob(new Blob([srt], { type: 'text/plain' }), `Untertitel ${new Date().toISOString().slice(0, 10)}.srt`))}>Mit Zeiten (SRT)</button>
            <button className="btn sm ghost" disabled={!text} onClick={() => { setText(''); setSrt(''); }}>Leeren</button>
          </div></div>
        <textarea className="notes-text" value={text} placeholder="Hier erscheint der erkannte Text. Er lässt sich direkt bearbeiten." onChange={(e) => setText(e.target.value)} />
        {msg && <p className="hint" style={{ margin: 0 }}>{msg}</p>}
        <Summary text={text} />
      </section>
    </div>
  );
}
