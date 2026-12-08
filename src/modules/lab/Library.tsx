import { useState } from 'react';
import { CATS, PARTS, defaults } from './parts.ts';
import { BOX, Sym } from './symbols.tsx';
import { EXPERIMENTS, type Experiment } from './experiments.ts';
import type { Tool } from './Canvas.tsx';

export function PartIcon({ type }: { type: string }) {
  const b = BOX[type] || [-20, -12, 20, 12], pad = 4;
  const p = defaults(PARTS.find((d) => d.type === type)!);
  return <svg className="sch" viewBox={`${b[0] - pad} ${b[1] - pad} ${b[2] - b[0] + 2 * pad} ${b[3] - b[1] + 2 * pad}`} preserveAspectRatio="xMidYMid meet">
    <g className="part"><Sym type={type} p={p} /></g>
  </svg>;
}

const GROUPS: Experiment['group'][] = ['Gleichstrom', 'Zeitverhalten', 'Wechselstrom', 'Drehstrom', 'Halbleiter', 'Steuerung', 'Beispiel'];

export default function Library({ tab, setTab, tool, setTool, exp, loadExp }: { tab: 'parts' | 'exp'; setTab: (t: 'parts' | 'exp') => void; tool: Tool; setTool: (t: Tool) => void; exp: string | null; loadExp: (e: Experiment) => void }) {
  const [q, setQ] = useState('');
  const ql = q.trim().toLowerCase();
  const hit = (s: string) => !ql || s.toLowerCase().includes(ql);
  return (
    <aside className="card lab-lib">
      <div className="lab-tabs">
        <button className={tab === 'parts' ? 'on' : ''} onClick={() => setTab('parts')}>Bauteile</button>
        <button className={tab === 'exp' ? 'on' : ''} onClick={() => setTab('exp')}>Versuche</button>
      </div>
      <div className="lab-scroll">
        {tab === 'parts' ? <>
          <input className="search" placeholder="Suchen …" value={q} onChange={(e) => setQ(e.target.value)} style={{ border: '1px solid var(--line)', borderRadius: 4, padding: '0 8px', background: 'var(--surface)' }} />
          {CATS.map((c) => {
            const items = PARTS.filter((d) => d.cat === c && (hit(d.name) || hit(d.type) || hit(d.prefix) || hit(d.doc)));
            if (!items.length) return null;
            return <div key={c} className="lab-cat">
              <h4>{c}</h4>
              <div className="lab-items">
                {items.map((d) => <button key={d.type} className={'lab-item' + (tool.k === 'place' && tool.type === d.type ? ' on' : '')} title={d.doc} draggable
                  onDragStart={(e) => { e.dataTransfer.setData('text/x-openlab-part', d.type); e.dataTransfer.effectAllowed = 'copy'; }}
                  onClick={() => setTool(tool.k === 'place' && tool.type === d.type ? { k: 'select' } : { k: 'place', type: d.type, rot: 0, flip: false })}>
                  <PartIcon type={d.type} />{d.name}
                </button>)}
              </div>
            </div>;
          })}
          <p className="hint" style={{ margin: 0 }}>Ziehen oder anklicken und im Plan platzieren. Anschluss anklicken und ziehen: Leitung.</p>
        </> : <>
          {GROUPS.map((gname) => {
            const items = EXPERIMENTS.filter((e) => e.group === gname);
            if (!items.length) return null;
            return <div key={gname} className="lab-cat" style={{ display: 'grid', gap: 4 }}>
              <h4>{gname === 'Beispiel' ? 'Beispielschaltungen' : gname}</h4>
              {items.map((e) => <button key={e.id} className={'lab-ex' + (exp === e.id ? ' on' : '')} onClick={() => loadExp(e)}><b>{e.title}</b><small>{e.goal}</small></button>)}
            </div>;
          })}
        </>}
      </div>
    </aside>
  );
}
