import { useMemo, useState } from 'react';
import registry from '@registry';
import type { AppView } from '../api';
import { useT, type Key } from '../i18n';
import { categoryOrder } from '../model';
import { Icon } from '../ui';

interface Project {
  id: string;
  name: string;
  category: string;
  phase: number;
  stage: string;
  stack: string;
  license: string | null;
  repository: string;
  repositoryStatus: string;
  location: string;
  nextMilestone: string;
  existingSeed: string | null;
  nameCheck: { status: string; note: string };
}

const STAGE_TONE: Record<string, string> = {
  'Not started': '',
  'Architecture defined': 'ou-info',
  'Implementation in progress': 'ou-info',
  'Functional prototype': 'ou-warn',
  Alpha: 'ou-warn',
  Beta: 'ou-ok',
  'Release candidate': 'ou-ok',
  Stable: 'ou-ok',
  Blocked: 'ou-error',
  Unverified: 'ou-error',
};

export function Ecosystem({ catalog }: { catalog: AppView[] }) {
  const t = useT();
  const projects = (registry as { projects: Project[] }).projects;
  const [open, setOpen] = useState<Record<string, boolean>>({});
  const [sel, setSel] = useState<string>(projects.find((p) => p.name === 'OpenHub')?.id ?? projects[0].id);
  const inCatalog = useMemo(() => new Set(catalog.map((a) => a.name.toLowerCase())), [catalog]);
  const groups = useMemo(() => {
    const m = new Map<string, Project[]>();
    for (const p of projects) m.set(p.category, [...(m.get(p.category) ?? []), p]);
    for (const l of m.values()) l.sort((a, b) => a.id.localeCompare(b.id));
    return categoryOrder([...m.keys()]).map((c) => [c, m.get(c)!] as const);
  }, [projects]);
  const p = projects.find((x) => x.id === sel)!;
  const isOpen = (c: string) => open[c] ?? true;

  return (
    <div className="hub-eco">
      <div className="hub-eco-tree">
        <p className="hub-lead">{t('ecoLead')}</p>
        <ul className="ou-tree" role="tree" aria-label={t('ecosystem')}>
          {groups.map(([cat, list]) => (
            <li key={cat} role="treeitem" aria-expanded={isOpen(cat)} aria-selected={false}>
              <div className="ou-row" onClick={() => setOpen({ ...open, [cat]: !isOpen(cat) })}>
                <Icon name="chev" className="ou-twisty" />
                <i className="hub-cat" style={{ background: `var(--ou-cat-${cat})` }} />
                <b>{t(`cat.${cat}` as Key)}</b>
                <span className="ou-muted" style={{ marginLeft: 'auto' }}>{t('projects', { n: list.length })}</span>
              </div>
              <ul role="group" className="hub-eco-grid">
                {list.map((x) => (
                  <li key={x.id} role="treeitem" aria-selected={x.id === sel} tabIndex={x.id === sel ? 0 : -1}
                    onClick={() => setSel(x.id)} onKeyDown={(e) => { if (e.key === 'Enter') setSel(x.id); }}>
                    <div className="ou-row hub-eco-item">
                      <span className="hub-eco-id">{x.id}</span>
                      <span className="hub-eco-name">{x.name}</span>
                      <span className={`ou-badge ${STAGE_TONE[x.stage] ?? ''}`}>{x.stage}</span>
                    </div>
                  </li>
                ))}
              </ul>
            </li>
          ))}
        </ul>
      </div>
      <aside className="hub-eco-detail">
        <div className="ou-panel-head">{p.id} · {p.name}</div>
        <div className="ou-props">
          <span className="ou-key">{t('stage')}</span><div className="ou-val"><span className={`ou-badge ${STAGE_TONE[p.stage] ?? ''}`}>{p.stage}</span></div>
          <span className="ou-key">{t('phase')}</span><div className="ou-val">{p.phase}</div>
          <span className="ou-key">{t('category')}</span><div className="ou-val">{t(`cat.${p.category}` as Key)}</div>
          <span className="ou-key">OpenHub</span><div className="ou-val">{inCatalog.has(p.name.toLowerCase()) ? t('inCatalog') : t('notInCatalog')}</div>
          <span className="ou-key">{t('licence')}</span><div className="ou-val">{p.license ?? '–'}</div>
          <span className="ou-key">{t('repository')}</span><div className="ou-val" title={p.repository}><span className="ou-trunc ou-mono">{p.repository.replace(/^https:\/\/github.com\/[^/]+\//, '')}</span>{p.repositoryStatus !== 'exists' && <span className="ou-unit">{p.location === 'planned-repository' ? t('repoPlanned') : p.location.replace('OpenSuite/', '')}</span>}</div>
        </div>
        <dl className="hub-eco-text">
          <dt>{t('stack')}</dt><dd>{p.stack}</dd>
          {p.existingSeed && <><dt>{t('seed')}</dt><dd>{p.existingSeed}</dd></>}
          {p.nextMilestone && <><dt>{t('next')}</dt><dd>{p.nextMilestone}</dd></>}
          <dt>{t('nameCheck')}</dt>
          <dd>{p.nameCheck.status === 'potential-conflict' ? <span className="hub-warn-text"><Icon name="alert" /> {p.nameCheck.note}</span> : p.nameCheck.note}</dd>
        </dl>
      </aside>
    </div>
  );
}
