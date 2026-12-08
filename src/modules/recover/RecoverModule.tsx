import { useEffect, useRef, useState } from 'react';
import { desktop } from '../../suite/platform';
import type { Integrity, Volume } from '../../../electron/recover/image.mjs';
import type { ExportMode, Hit, OpenSource, ScanMode, SmartInfo, Status, WorkerRequest, WorkerUpdate } from './types';
import './recover.css';

const api = desktop?.recover;
const labels: Record<Integrity, string> = {
  verified: 'Struktur & Prüfsummen intakt',
  bounded: 'Dateigrenzen erkannt',
  partial: 'Unvollständig',
  corrupt: 'Beschädigt',
  unknown: 'Integrität ungeprüft',
};
const phases = {
  quick: 'Dateisystemscan', deep: 'Tiefenscan', volumes: 'Volume-Suche',
  files: 'Wiederherstellung', image: 'Abbilderstellung', report: 'Berichtexport',
};
const mib = (size: number) => size >= 1024 ** 2
  ? `${(size / 1024 ** 2).toLocaleString('de', { maximumFractionDigits: 1 })} MiB`
  : `${size.toLocaleString('de')} B`;
const initial: Status = { busy: false, progress: 0, complete: false, total: 0, hits: [], volumes: [], results: [] };
const pageSize = 100;

export default function RecoverModule() {
  const [info, setInfo] = useState<Awaited<ReturnType<NonNullable<typeof api>['info']>>>();
  const [source, setSource] = useState<OpenSource>();
  const [image, setImage] = useState<File>();
  const [disk, setDisk] = useState('');
  const [scope, setScope] = useState(-1);
  const [mode, setMode] = useState<ScanMode>('deep');
  const [state, setState] = useState<Status>(initial);
  const [pending, setPending] = useState(false);
  const [failure, setFailure] = useState('');
  const [smart, setSmart] = useState<SmartInfo | null>();
  const [savedReport, setSavedReport] = useState<string>();
  const [selected, setSelected] = useState<Set<number>>(new Set());
  const [search, setSearch] = useState('');
  const [filter, setFilter] = useState<Integrity | ''>('');
  const [page, setPage] = useState(0);
  const [preview, setPreview] = useState<{ url: string; name: string }>();
  const worker = useRef<Worker | undefined>(undefined);
  const alive = useRef(true);

  useEffect(() => {
    alive.current = true;
    return () => { alive.current = false; worker.current?.terminate(); };
  }, []);
  useEffect(() => { if (preview) return () => URL.revokeObjectURL(preview.url); }, [preview]);

  const refresh = async () => { if (api) setInfo(await api.info()); };
  useEffect(() => { void refresh().catch((error) => setFailure(String(error))); }, []);

  function localWorker(request: WorkerRequest, receive: (update: WorkerUpdate) => void) {
    worker.current?.terminate();
    const active = new Worker(new URL('./image-worker.ts', import.meta.url), { type: 'module' });
    worker.current = active;
    const update = (data: WorkerUpdate) => {
      if (worker.current !== active) return;
      if (data.done) { active.terminate(); worker.current = undefined; }
      receive(data);
    };
    active.onmessage = ({ data }: MessageEvent<WorkerUpdate>) => update(data);
    active.onerror = () => update({ done: true, error: 'Der Analyseprozess wurde unerwartet beendet.' });
    active.postMessage(request);
  }
  function reset(volumes: Volume[]) {
    setState({ ...initial, volumes });
    setScope(-1);
    setSmart(undefined);
    setSelected(new Set());
    setPage(0);
    setPreview(undefined);
    setFailure('');
  }
  async function run(action: () => Promise<void>) {
    setFailure('');
    setPending(true);
    try { await action(); }
    catch (error) { setFailure(String(error)); }
    finally { setPending(false); }
  }
  async function openNative(id: string | null) {
    await run(async () => {
      const next = await api?.open(id);
      if (next) { reset(next.volumes); setSource(next); setImage(undefined); }
    });
  }
  function openImage(file?: File) {
    if (!file?.size) { setFailure('Das Abbild ist leer.'); return; }
    setPending(true);
    localWorker({ file }, ({ done, volumes, error }) => {
      if (!done) return;
      setPending(false);
      if (error) { setFailure(error); return; }
      setImage(file);
      setSource({ name: file.name, size: file.size, raw: false, volumes: volumes ?? [] });
      reset(volumes ?? []);
    });
  }
  async function poll(cursor: number, retained: Hit[] = []) {
    if (!api) return;
    for (;;) {
      const status = await api.status(cursor);
      if (!alive.current) return;
      retained = [...retained, ...status.hits];
      cursor += status.hits.length;
      setState({ ...status, hits: retained });
      if (!status.busy && cursor >= status.total) return;
      if (cursor >= status.total) await new Promise((resolve) => window.setTimeout(resolve, 160));
    }
  }
  function start(resume = false) {
    if (!resume) { setSelected(new Set()); setPage(0); }
    setPreview(undefined);
    setFailure('');
    if (api) {
      void run(async () => {
        await api.scan(mode, scope, resume);
        await poll(resume ? state.hits.length : 0, resume ? state.hits : []);
      });
      return;
    }
    if (!image) return;
    setState((old) => ({
      ...old, phase: mode, checkpoint: undefined, progress: resume ? old.progress : 0,
      busy: true, complete: false, hits: resume ? old.hits : [], total: resume ? old.total : 0, error: '',
    }));
    localWorker({
      file: image, mode, scope: mode === 'deep' ? state.volumes[scope] : undefined,
      offset: resume ? state.checkpoint?.offset : undefined, remaining: resume ? 10000 - state.total : 10000,
    }, (data) => {
      setState((old) => {
        const hits = [...old.hits, ...(data.hits ?? []).map((hit, index) => ({ ...hit, id: old.hits.length + index }))];
        const volumes = [...old.volumes, ...(data.volumes ?? []).filter((volume) => !old.volumes.some((known) => known.offset === volume.offset))];
        return {
          ...old, hits, volumes, total: hits.length, progress: data.progress ?? old.progress,
          busy: !data.done, complete: data.complete ?? false, error: data.error,
          checkpoint: data.offset === undefined ? undefined : { mode, index: scope, offset: data.offset },
        };
      });
    });
  }
  async function cancel() {
    try {
      if (api) await api.cancel();
      else worker.current?.postMessage({ cancel: true } satisfies WorkerRequest);
    } catch (error) { setFailure(String(error)); }
  }
  function exportTo(mode: ExportMode) {
    void run(async () => {
      if (await api?.export(mode, mode === 'files' ? [...selected] : [])) await poll(state.hits.length, state.hits);
    });
  }
  async function showPreview(hit: Hit) {
    await run(async () => {
      const bytes = api ? await api.preview(hit.id) : image?.slice(hit.offset, hit.offset + hit.size);
      if (!bytes) return;
      const blob = new Blob([bytes], { type: hit.extension === 'png' ? 'image/png' : 'image/jpeg' });
      setPreview({ url: URL.createObjectURL(blob), name: hit.name });
    });
  }

  const locked = pending || state.busy;
  const matching = state.hits.filter((hit) =>
    (!filter || hit.integrity === filter) &&
    `${hit.path ?? hit.name} ${hit.extension}`.toLocaleLowerCase().includes(search.trim().toLocaleLowerCase()));
  const pages = Math.max(1, Math.ceil(matching.length / pageSize));
  const currentPage = Math.min(page, pages - 1);
  const rows = matching.slice(currentPage * pageSize, (currentPage + 1) * pageSize);
  const groups = new Map<string, Hit[]>();
  for (const hit of rows) {
    const folder = hit.path?.slice(0, hit.path.lastIndexOf('/') + 1) || (hit.inode ? '/' : 'Signaturfunde');
    const group = groups.get(folder);
    if (group) group.push(hit);
    else groups.set(folder, [hit]);
  }
  const toggle = (id: number) => setSelected((previous) => {
    const next = new Set(previous);
    if (next.has(id)) next.delete(id); else next.add(id);
    return next;
  });
  return <div className="recover-module">
    <aside className="recover-controls">
      <section className="recover-card">
        <h2>Quelle</h2>
        {api ? <button className="btn" disabled={locked} onClick={() => void openNative(null)}>Abbild öffnen</button>
          : <label className="recover-file">Rohabbild auswählen<input type="file" disabled={locked} onChange={(event) => {
            openImage(event.currentTarget.files?.[0]);
            event.currentTarget.value = '';
          }} /></label>}
        {info?.native && <div className="recover-fields">
          <label htmlFor="recover-disk">Physischer Datenträger</label>
          <select id="recover-disk" value={disk} disabled={locked} onChange={(event) => setDisk(event.target.value)}>
            <option value="">Datenträger auswählen</option>
            {info.disks.map((item) => <option value={item.id} key={item.id}>{[item.name, item.model, item.bus, mib(item.size)].filter(Boolean).join(' · ')}</option>)}
          </select>
          <div className="recover-actions">
            <button className="btn sm" disabled={locked || !disk} onClick={() => void openNative(disk)}>Schreibgeschützt öffnen</button>
            <button className="btn sm" disabled={locked} onClick={() => void run(refresh)}>Aktualisieren</button>
          </div>
        </div>}
        {source && <p className="recover-source"><strong>{source.name}</strong><span className="muted">{mib(source.size)} · Lesezugriff</span></p>}
        {source?.raw && api && <div className="recover-fields">
          <button className="btn sm" disabled={locked} onClick={() => void run(async () => setSmart(await api.smart()))}>SMART-Daten lesen</button>
          {smart === null && <p className="muted">SMART-Daten nicht verfügbar.</p>}
          {smart && <p>{[
            smart.passed === null ? '' : smart.passed ? 'SMART-Selbstbewertung bestanden' : 'SMART meldet einen Fehler',
            smart.temperature === null ? '' : `${smart.temperature} °C`,
            smart.hours === null ? '' : `${smart.hours} Betriebsstunden`,
          ].filter(Boolean).join(' · ')}</p>}
        </div>}
        {!info?.native && <p className="muted">Auf dieser Plattform steht die Rohabbildanalyse zur Verfügung.</p>}
      </section>
      <section className="recover-card">
        <h2>Volumes und Scan</h2>
        <label htmlFor="recover-scope">Scanbereich</label>
        <select id="recover-scope" value={scope} disabled={!source || locked || mode === 'volumes'} onChange={(event) => setScope(Number(event.target.value))}>
          <option value={-1}>Gesamte Quelle</option>
          {state.volumes.map((volume, index) => <option key={volume.offset} value={index} disabled={mode === 'deep' && !volume.size}>
            {volume.type} · {volume.filesystem || 'Unbekannt'} · 0x{volume.offset.toString(16)}{volume.size ? ` · ${mib(volume.size)}` : ''}
          </option>)}
        </select>
        <label htmlFor="recover-mode">Scanmethode</label>
        <select id="recover-mode" value={mode} disabled={locked} onChange={(event) => {
          setMode(event.target.value as ScanMode);
          if (event.target.value === 'deep' && state.volumes[scope]?.size === 0) setScope(-1);
        }}>
          <option value="deep">Tiefenscan nach Dateisignaturen</option>
          <option value="volumes">Verlorene Volumes suchen</option>
          <option value="quick" disabled={!info?.quick}>Gelöschte Dateien im Dateisystem suchen</option>
        </select>
        {info?.native && !info.quick && <p className="muted">Der Dateisystemscan benötigt das optionale Paket The Sleuth Kit.</p>}
        <div className="recover-actions">
          <button className="btn pri" disabled={!source || locked || (mode === 'quick' && scope === -1 && state.volumes.some((volume) => volume.offset > 0 && volume.size > 0))} onClick={() => start()}>Scan starten</button>
          {!locked && state.checkpoint?.mode === mode && state.checkpoint.index === scope &&
            <button className="btn" onClick={() => start(true)}>Fortsetzen</button>}
          {state.busy && <button className="btn" onClick={() => void cancel()}>Abbrechen</button>}
        </div>
        {state.volumes.length > 0 && <ul className="recover-volumes">
          {state.volumes.map((volume) => <li key={volume.offset}>{volume.type} · {volume.filesystem || 'Unbekannt'} <code>0x{volume.offset.toString(16)}</code></li>)}
        </ul>}
      </section>
      <details className="recover-card">
        <summary>Grenzen der Datenrettung</summary>
        <p>SSD-TRIM, überschriebene Sektoren und Verschlüsselung können Dateien unlesbar machen. Beim Signaturscan können fragmentierte Dateien unvollständig oder beschädigt sein.</p>
        <p>Bei Klickgeräuschen, häufigen Lesefehlern oder Verbindungsabbrüchen den Scan stoppen. Jeder weitere Leseversuch kann einen physisch defekten Datenträger zusätzlich belasten.</p>
      </details>
    </aside>
    <div className="recover-results">
      {(failure || state.error) && <p role="alert" className="recover-error">{failure || state.error}</p>}
      {state.phase && <section className="recover-card" aria-live="polite">
        <strong>{phases[state.phase]} · {state.busy ? 'Läuft' : state.complete ? 'Abgeschlossen' : 'Unvollständig'}</strong>
        {(state.phase !== 'quick' || state.busy) && <progress aria-label="Fortschritt" max={1} value={state.phase === 'quick' && state.busy ? undefined : state.progress} />}
      </section>}
      <section className="recover-card">
        <div className="recover-heading"><h2>Dateifunde</h2><span className="muted">{matching.length} von {state.total}</span></div>
        <div className="recover-actions">
          <input type="search" aria-label="Dateifunde suchen" placeholder="Name, Pfad oder Endung" value={search} onChange={(event) => { setSearch(event.target.value); setPage(0); }} />
          <select aria-label="Nach Integrität filtern" value={filter} onChange={(event) => { setFilter(event.target.value as Integrity | ''); setPage(0); }}>
            <option value="">Alle Integritätsstufen</option>
            {Object.entries(labels).map(([key, value]) => <option key={key} value={key}>{value}</option>)}
          </select>
        </div>
        {rows.length === 0 && <p className="muted">{state.total ? 'Keine passenden Funde.' : 'Keine Dateifunde vorhanden.'}</p>}
        {[...groups].map(([folder, hits]) => <details key={folder} className="recover-group" open>
          <summary>{folder}</summary>
          <div className="recover-table"><table>
            <thead><tr><th>Datei</th><th>Grösse</th><th>Integrität</th><th>Vorschau</th></tr></thead>
            <tbody>{hits.map((hit) => <tr key={hit.id}>
              <td>{info?.native && <input type="checkbox" aria-label={`${hit.name} auswählen`} checked={selected.has(hit.id)} disabled={locked || !hit.size} onChange={() => toggle(hit.id)} />} {hit.name}
                <small className="muted">{hit.inode ? `Inode ${hit.inode}` : `0x${hit.offset.toString(16)}`}
                  {hit.dimensions ? ` · ${hit.dimensions.join(' × ')} px` : ''}
                  {hit.modified ? ` · ${new Date(hit.modified * 1000).toLocaleString('de')}` : ''}
                </small></td>
              <td>{hit.size ? mib(hit.size) : '–'}</td><td>{labels[hit.integrity]}</td>
              <td>{!hit.inode && hit.size > 0 && hit.size <= 8 * 1024 * 1024 && ['jpg', 'png'].includes(hit.extension) &&
                <button className="btn sm" disabled={locked} onClick={() => void showPreview(hit)}>Ansehen</button>}</td>
            </tr>)}</tbody>
          </table></div>
        </details>)}
        {pages > 1 && <div className="recover-actions">
          <button className="btn sm" disabled={currentPage === 0} onClick={() => setPage(currentPage - 1)}>Zurück</button>
          <span>{currentPage + 1} / {pages}</span>
          <button className="btn sm" disabled={currentPage + 1 >= pages} onClick={() => setPage(currentPage + 1)}>Weiter</button>
        </div>}
      </section>
      {preview && <section className="recover-card">
        <div className="recover-heading"><h2>{preview.name}</h2><button className="btn sm" onClick={() => setPreview(undefined)}>Schliessen</button></div>
        <img className="recover-preview" src={preview.url} alt={preview.name} />
      </section>}
      {info?.native && source && <section className="recover-card">
        <h2>Wiederherstellung und Bericht</h2>
        <p className="muted">Das Ziel muss auf einem anderen physischen Datenträger liegen.
          {!source.raw && ' Wähle für Abbildfunde auch ein anderes Laufwerk als das ursprüngliche Medium.'}</p>
        <div className="recover-actions">
          <button className="btn pri" disabled={locked || !selected.size} onClick={() => exportTo('files')}>Auswahl retten ({selected.size})</button>
          {source.raw && <button className="btn" disabled={locked} onClick={() => exportTo('image')}>Rohabbild erstellen</button>}
          <button className="btn" disabled={locked || !state.phase} onClick={() => exportTo('report')}>Sitzung als JSON speichern</button>
        </div>
        {state.results.length > 0 && <ul className="recover-outputs">{state.results.map((result) =>
          <li key={result.name}><strong>{result.name}</strong> · {mib(result.bytes)}<br /><code>SHA-256 {result.sha256}</code></li>)}</ul>}
      </section>}
      <details className="recover-card">
        <summary>Gespeicherten Bericht ansehen</summary>
        <label className="recover-file">OpenRecover JSON-Bericht
          <input type="file" accept=".json,application/json" onChange={(event) => {
            const file = event.currentTarget.files?.[0];
            event.currentTarget.value = '';
            if (!file) return;
            void run(async () => {
              if (file.size > 32 * 1024 * 1024) throw new Error('Der Bericht ist zu gross.');
              const text = await file.text();
              const report = JSON.parse(text);
              if (report?.version !== 1 || !Array.isArray(report.hits) || !Array.isArray(report.outputs)) throw new Error('Ungültiger OpenRecover-Bericht.');
              setSavedReport(text);
            });
          }} />
        </label>
        {savedReport && <pre className="recover-report">{savedReport}</pre>}
      </details>
    </div>
  </div>;
}
