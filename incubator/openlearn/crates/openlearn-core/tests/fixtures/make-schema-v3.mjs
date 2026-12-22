import { execFileSync } from 'node:child_process';
import { copyFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
const [bin, data, out] = process.argv.slice(2);
const ipc = (cmd, args) => { const r = JSON.parse(execFileSync(bin, ['--data', data, 'ipc', cmd, JSON.stringify(args)]).toString()); if ('err' in r) throw new Error(cmd + ': ' + r.err); return r.ok; };
const today = '2026-12-15';
ipc('example_load', {});
const right = (a) => a.type === 'numeric' ? String(a.value) : a.type === 'text' ? a.accepted[0] : a.correct;
const wrongChoice = (a) => a.choices.findIndex((_, i) => !a.correct.includes(i));
const sid = ipc('subject_save', { name: 'Own notes' });
const tid = ipc('topic_save', { subject_id: sid, name: 'Positions', weight: 1, factor: 2.5 });
ipc('question_save', { question: { topic_id: tid, prompt: 'Which statements hold?', answer: { type: 'multiple', choices: ['first', 'second', 'third', 'all of the above'], correct: [0, 1, 2] }, points: 3 } });
const qs = ipc('questions', {});
for (const [i, q] of qs.slice(0, 10).entries()) {
  for (const [k, d] of ['2026-12-01', '2026-12-04', '2026-12-09'].entries()) {
    ipc('practice_answer', { id: q.id, response: (i + k) % 3 ? right(q.answer) : null, today: d, ms: 2000 + i * 100 });
  }
}
const full = Object.fromEntries(qs.map((q) => [q.id, q.answer]));
const e = ipc('exam_start', { config: { count: 35, step: 0.25, seed: 7 } });
const responses = {};
let m = 0;
e.questions.forEach((q, i) => {
  const a = full[q.id];
  if (a.type === 'multiple') responses[q.pos] = [a.correct.slice().reverse(), [a.correct[0]], [...a.correct, wrongChoice(a)], [wrongChoice(a)], a.correct.slice(1)][m++ % 5];
  else if (a.type === 'single') responses[q.pos] = i % 2 ? a.correct : (a.correct + 1) % a.choices.length;
  else if (i % 3) responses[q.pos] = right(a);
});
ipc('exam_submit', { id: e.id, responses, today });
const gone = ipc('exam_start', { config: { count: 4, seed: 2 } });
ipc('exam_answer', { id: gone.id, pos: 1, response: null });
ipc('exam_abandon', { id: gone.id });
const open = ipc('exam_start', { config: { count: 35, step: 0.1, time_limit_min: 45, seed: 11 } });
for (const q of open.questions.slice(0, 20)) ipc('exam_answer', { id: open.id, pos: q.pos, response: right(full[q.id]), view: q.pos });
const exams = [e.id, gone.id, open.id].map((id) => { const x = ipc('exam_get', { id }); delete x.server_now; return x; });
writeFileSync(join(out, 'schema-v3-expected.json'), JSON.stringify({
  exams, list: ipc('exams', {}), stats: ipc('stats', { today }), questions: ipc('questions', { today }), mistakes: ipc('practice_queue', { mode: 'mistakes', today }),
}) + '\n');
copyFileSync(join(data, 'openlearn.sqlite'), join(out, 'schema-v3.sqlite'));
