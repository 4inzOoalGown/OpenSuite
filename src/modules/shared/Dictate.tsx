// Diktier-Knopf für beliebige Textfelder: klicken, sprechen, nochmals klicken → Text (offline mit whisper.cpp).
import { useEffect, useRef, useState } from 'react';
import { Icon } from '../../suite/icons';
import { desktop } from '../../suite/platform';
import { moduleSettings } from '../../suite/settings';

let available: Promise<boolean> | null = null;
const speechOk = () => (available ??= desktop ? desktop.speechModels().then((r) => r.ok && r.models.some((m) => m.have), () => false) : Promise.resolve(false));
const errText = (e: any) => String(e?.message || e).replace(/^Error invoking remote method '[^']+': (Error: )?/, '');

export function Dictate({ onText, title = 'Diktieren', label, className = 'mini-btn' }: { onText: (text: string) => void; title?: string; label?: string; className?: string }) {
  const [ok, setOk] = useState(false);
  const [state, setState] = useState<'idle' | 'rec' | 'busy'>('idle');
  const [sec, setSec] = useState(0);
  const [level, setLevel] = useState(0);
  const [err, setErr] = useState('');
  const r = useRef<{ rec: MediaRecorder; chunks: Blob[]; stream: MediaStream; ctx: AudioContext; timer: number } | null>(null);
  useEffect(() => { speechOk().then(setOk); return () => { const m = r.current; if (m) { clearInterval(m.timer); m.stream.getTracks().forEach((t) => t.stop()); m.ctx.close(); } }; }, []);
  if (!ok) return null;

  async function start() {
    setErr('');
    try {
      const stream = await navigator.mediaDevices.getUserMedia({ audio: { echoCancellation: true, noiseSuppression: true } });
      const ctx = new AudioContext(), an = ctx.createAnalyser(); an.fftSize = 512; ctx.createMediaStreamSource(stream).connect(an);
      const data = new Uint8Array(an.fftSize), rec = new MediaRecorder(stream, { mimeType: 'audio/webm;codecs=opus' }), chunks: Blob[] = [];
      rec.ondataavailable = (e) => chunks.push(e.data);
      const t0 = Date.now();
      const timer = window.setInterval(() => { an.getByteTimeDomainData(data); let mx = 0; for (const v of data) mx = Math.max(mx, Math.abs(v - 128)); setLevel(mx / 128); setSec((Date.now() - t0) / 1000); }, 120);
      rec.start(1000); r.current = { rec, chunks, stream, ctx, timer }; setSec(0); setState('rec');
    } catch (e) { setErr('Mikrofon: ' + errText(e)); }
  }
  async function stop() {
    const m = r.current; if (!m) return;
    await new Promise<void>((res) => { m.rec.onstop = () => res(); m.rec.stop(); });
    clearInterval(m.timer); m.stream.getTracks().forEach((t) => t.stop()); m.ctx.close(); r.current = null;
    setState('busy');
    try {
      const o = moduleSettings<{ model: string; lang: string; prompt: string }>('speech', { model: 'ggml-small-q5_1.bin', lang: 'de', prompt: '' });
      const res = await desktop!.speechRun({ model: o.model, lang: o.lang, prompt: o.prompt || undefined, data: new Uint8Array(await new Blob(m.chunks).arrayBuffer()), ext: 'webm' });
      const t = res.text.replace(/\s*\n\s*/g, ' ').trim();
      if (t) onText(t); else setErr('Nichts verstanden.');
    } catch (e) { setErr(errText(e)); } finally { setState('idle'); }
  }
  const tip = state === 'rec' ? 'Stopp: Text einfügen' : state === 'busy' ? 'Text wird erkannt …' : `${title} (offline)`;
  return (
    <span className="dictate">
      <button type="button" className={className + ' dict-btn' + (state === 'rec' ? ' rec' : '')} title={err || tip} disabled={state === 'busy'} onClick={() => (state === 'rec' ? stop() : start())}
        style={state === 'rec' ? { boxShadow: `0 0 0 ${2 + level * 6}px rgba(220,60,60,.35)` } : undefined}>
        {state === 'rec' ? <span className="sq" /> : state === 'busy' ? <span className="spin" /> : <Icon name="mic" />}
        {state === 'rec' ? `${Math.floor(sec / 60)}:${String(Math.floor(sec % 60)).padStart(2, '0')}` : label}
      </button>
      {err && <small className="bad dict-err">{err}</small>}
    </span>
  );
}
