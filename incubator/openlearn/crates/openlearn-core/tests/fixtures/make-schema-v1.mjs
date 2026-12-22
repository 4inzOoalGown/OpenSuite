import { execFileSync } from 'node:child_process';
const [bin, data] = process.argv.slice(2);
const ipc = (cmd, args) => { const r = JSON.parse(execFileSync(bin, ['--data', data, 'ipc', cmd, JSON.stringify(args)]).toString()); if ('err' in r) throw new Error(cmd + ': ' + r.err); return r.ok; };
ipc('example_load', {});
const right = (a) => a.type === 'single' ? a.correct : a.type === 'multiple' ? a.correct : a.type === 'true_false' ? a.correct : a.type === 'numeric' ? String(a.value) : a.accepted[0];
const qs = ipc('questions', {});
let day = ['2026-11-20', '2026-11-21', '2026-11-23', '2026-11-27'];
for (const [i, q] of qs.slice(0, 12).entries()) {
  for (const [k, d] of day.entries()) {
    const ok = (i + k) % 3 !== 0;
    ipc('practice_answer', { id: q.id, response: ok ? right(q.answer) : null, today: d });
  }
}
const sid = ipc('subject_save', { name: 'Own notes' });
const tid = ipc('topic_save', { subject_id: sid, name: 'Formulas', weight: 2 });
ipc('question_save', { question: { topic_id: tid, prompt: 'What is 2 + 2?', answer: { type: 'numeric', value: 4, tolerance: 0, unit: '' }, explanation: 'Basic arithmetic', source: 'Own', points: 2 } });
const e = ipc('exam_start', { config: { count: 6, step: 0.5, seed: 7 } });
const full = Object.fromEntries(ipc('questions', {}).map((q) => [q.id, q]));
const resp = {};
e.questions.forEach((q, i) => { if (i % 2 === 0) resp[String(q.pos)] = right(full[q.id].answer); });
const r = ipc('exam_submit', { id: e.id, responses: resp });
console.log('submitted exam', e.id, 'grade', r.grade, r.points, '/', r.max);
const open = ipc('exam_start', { config: { count: 5, step: 0.25, time_limit_min: 20, seed: 11 } });
console.log('open exam', open.id, open.count);
