import { readFileSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { dirname, join } from 'node:path';

const here = dirname(fileURLToPath(import.meta.url));
export const REGISTRY = join(here, '..', 'registry.json');

const REQUIRED = ['id', 'name', 'category', 'phase', 'repository', 'repositoryStatus', 'location', 'stack', 'stage', 'build', 'tests', 'nameCheck'];
const REPO_STATUS = ['exists', 'not-found', 'created'];
const NAME_STATUS = ['unchecked', 'potential-conflict', 'clear', 'renamed'];

export function validate(reg) {
  const errors = [];
  if (reg.schemaVersion !== 1) errors.push('schemaVersion must be 1');
  const names = new Set();
  const ids = new Set();
  for (const p of reg.projects ?? []) {
    const at = p.name ?? p.id ?? '?';
    for (const k of REQUIRED) if (p[k] === undefined || p[k] === '') errors.push(`${at}: missing ${k}`);
    if (ids.has(p.id)) errors.push(`${at}: duplicate id ${p.id}`);
    if (names.has(p.name?.toLowerCase())) errors.push(`${at}: duplicate name`);
    ids.add(p.id); names.add(p.name?.toLowerCase());
    if (!reg.categories?.[p.category]) errors.push(`${at}: unknown category ${p.category}`);
    if (!reg.stages?.includes(p.stage)) errors.push(`${at}: unknown stage ${p.stage}`);
    if (!REPO_STATUS.includes(p.repositoryStatus)) errors.push(`${at}: bad repositoryStatus ${p.repositoryStatus}`);
    if (!NAME_STATUS.includes(p.nameCheck?.status)) errors.push(`${at}: bad nameCheck.status`);
    if (!/^https:\/\/github\.com\/[\w.-]+\/[\w.-]+\.git$/.test(p.repository ?? '')) errors.push(`${at}: repository must be a github .git URL`);
    if (!Number.isInteger(p.phase) || p.phase < 0 || p.phase > 10) errors.push(`${at}: phase out of range`);
    if (p.stage !== 'Not started' && p.stage !== 'Architecture defined' && p.build === 'none' && p.tests === 'none')
      errors.push(`${at}: stage ${p.stage} needs a build or test record`);
  }
  for (const p of reg.projects ?? [])
    for (const d of p.dependencies ?? []) if (!names.has(d.toLowerCase())) errors.push(`${p.name}: unknown dependency ${d}`);
  return errors;
}

const esc = (s) => String(s ?? '').replace(/\|/g, '\\|').replace(/\n/g, ' ');

export function render(reg) {
  const out = [];
  const ps = reg.projects;
  const count = (f) => ps.filter(f).length;
  out.push('# Ecosystem dashboard', '');
  out.push(`Generated from [registry.json](registry.json) by \`node ecosystem/tools/registry.mjs render\`. Last registry update: ${reg.updated}. Do not edit by hand.`, '');
  out.push('| Stage | Projects |', '|---|---|');
  for (const s of reg.stages) { const n = count((p) => p.stage === s); if (n) out.push(`| ${s} | ${n} |`); }
  out.push(`| **Total** | **${ps.length}** |`, '');
  out.push(`Repositories that exist: ${count((p) => p.repositoryStatus === 'exists')}. Names with a potential conflict to resolve before public release: ${count((p) => p.nameCheck.status === 'potential-conflict')}.`, '');
  for (const [key, label] of Object.entries(reg.categories)) {
    const list = ps.filter((p) => p.category === key).sort((a, b) => a.id.localeCompare(b.id));
    if (!list.length) continue;
    out.push(`## ${label}`, '');
    out.push('| ID | Project | Phase | Stage | Version | Stack | Licence | Build | Tests | Repository | Next milestone |', '|---|---|---|---|---|---|---|---|---|---|---|');
    for (const p of list) {
      const repo = p.repositoryStatus === 'exists' ? `[repo](${p.repository.replace(/\.git$/, '')})` : p.location.startsWith('OpenSuite/') ? `\`${p.location}\`` : 'not found';
      out.push(`| ${p.id} | ${p.nameCheck.status === 'potential-conflict' ? `${p.name} ⚠` : p.name} | ${p.phase} | ${p.stage} | ${p.version ?? '–'} | ${esc(p.stack)} | ${esc(p.license ?? '–')}${p.licenseStatus === 'proposed' ? ' (proposed)' : ''} | ${esc(p.build)} | ${esc(p.tests)} | ${repo} | ${esc(p.nextMilestone || '–')} |`);
    }
    out.push('');
  }
  out.push('## Name checks', '', '⚠ marks names that collide with an existing project or trademark known from general knowledge. None of these were checked against trademark registers in this session.', '');
  out.push('| Project | Possible conflict |', '|---|---|');
  for (const p of ps.filter((x) => x.nameCheck.status === 'potential-conflict')) out.push(`| ${p.name} | ${esc(p.nameCheck.note)} |`);
  out.push('', '## Repositories to create', '', 'Not yet on GitHub. Create each empty (no README, licence or .gitignore) so incubated code can be pushed into it with its history.', '');
  out.push('| Phase | Repositories |', '|---|---|');
  const missing = ps.filter((x) => x.repositoryStatus === 'not-found');
  for (const ph of [...new Set(missing.map((x) => x.phase))].sort((a, b) => a - b)) {
    out.push(`| ${ph} | ${missing.filter((x) => x.phase === ph).sort((a, b) => a.id.localeCompare(b.id)).map((x) => `\`${x.repository.replace('https://github.com/', '')}\``).join(', ')} |`);
  }
  out.push('', '## Existing code that seeds a planned project', '', '| Project | Seed |', '|---|---|');
  for (const p of ps.filter((x) => x.existingSeed)) out.push(`| ${p.name} | ${esc(p.existingSeed)} |`);
  out.push('');
  return out.join('\n');
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const reg = JSON.parse(readFileSync(REGISTRY, 'utf8'));
  const errors = validate(reg);
  if (errors.length) { console.error(errors.join('\n')); process.exit(1); }
  const cmd = process.argv[2] ?? 'check';
  const target = join(here, '..', 'DASHBOARD.md');
  const md = render(reg);
  if (cmd === 'render') { writeFileSync(target, md); console.log(`ok: ${reg.projects.length} projects, DASHBOARD.md written`); }
  else {
    let cur = '';
    try { cur = readFileSync(target, 'utf8'); } catch {}
    if (cur !== md) { console.error('DASHBOARD.md is out of date: run node ecosystem/tools/registry.mjs render'); process.exit(1); }
    console.log(`ok: ${reg.projects.length} projects valid, dashboard current`);
  }
}
