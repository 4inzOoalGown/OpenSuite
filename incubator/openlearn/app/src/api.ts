export type Kind = 'single' | 'multiple' | 'true_false' | 'numeric' | 'text';
export const KINDS: Kind[] = ['single', 'multiple', 'true_false', 'numeric', 'text'];
export type OriginFilter = 'all' | 'user' | 'imported' | 'ai' | 'not_ai';
export type Step = 0.1 | 0.25 | 0.5;

export type Origin = { kind: 'user' } | { kind: 'imported'; source: string } | { kind: 'ai'; model: string; date: string };

export type Answer =
  | { type: 'single'; choices: string[]; correct: number }
  | { type: 'multiple'; choices: string[]; correct: number[] }
  | { type: 'true_false'; correct: boolean }
  | { type: 'numeric'; value: number; tolerance: number; unit: string }
  | { type: 'text'; accepted: string[]; match: 'exact' | 'normalised' };

export type PublicAnswer = { type: Kind; choices?: string[]; unit?: string };

export interface Question {
  id: number;
  topic_id: number;
  subject: string;
  topic: string;
  prompt: string;
  answer: Answer;
  explanation: string;
  source: string;
  points: number;
  origin: Origin;
  created: number;
  updated: number;
  card?: { box: number; due: string | null };
}

export interface PublicQuestion {
  id: number;
  topic_id: number;
  subject: string;
  topic: string;
  prompt: string;
  answer: PublicAnswer;
  points: number;
  origin: Origin;
  pos?: number;
  card?: { box: number; due: string | null; new: boolean };
}

export interface Topic { id: number; subject_id: number; name: string; weight: number; questions: number; ai: number; due: number; new: number }
export interface Subject { id: number; name: string; topics: Topic[] }

export interface Info {
  version: string; data: string; db: string; algorithm: string; intervals: number[]; steps: number[]; pass: number;
  default_count: number; max_count: number; weak_below: number; weak_min_answers: number;
}

export interface Queue {
  algorithm: string; intervals: number[]; today: string; due_total: number; new_total: number; later: number; next_due: string | null;
  questions: PublicQuestion[];
}

export interface Checked {
  id: number; correct: boolean; expected: string; answer: Answer; explanation: string; source: string; origin: Origin;
  box_before: number; box_after: number; due: string; interval: number;
}

export interface ExamConfig {
  count: number; subject_id: number | null; weights: Record<string, number>; origin: OriginFilter; time_limit_min: number | null; step: Step; seed?: number;
}

export interface ExamPlan { count: number; drawn: number; topics: { topic_id: number; name: string; weight: number; available: number; drawn: number }[] }

export interface OpenExam {
  id: number; status: 'open'; started: number; time_limit_s: number | null; step: number; requested: number; count: number; available?: number;
  questions: PublicQuestion[];
}

export interface ResultItem {
  pos: number; question_id: number; subject: string; topic: string; prompt: string; answer: PublicAnswer; response: unknown; answered: boolean;
  response_display: string; correct_display: string; correct: boolean; awarded: number; points: number; explanation: string; source: string; origin: Origin;
}

export interface ExamResult {
  id: number; status: 'submitted'; started: number; finished: number; duration_ms: number; time_limit_s: number | null; timed_out: boolean;
  step: number; requested: number; count: number; points: number; max: number; raw: number; grade: number; passed: boolean; formula: string;
  ai_items: number; items: ResultItem[]; topics: { subject: string; topic: string; count: number; correct: number; points: number; max: number }[];
}

export interface ExamSummary {
  id: number; started: number; finished: number | null; status: 'open' | 'submitted'; count: number; requested: number; points: number | null; max: number | null;
  grade: number | null; passed: boolean | null; timed_out: boolean; time_limit_s: number | null; step: number; ai_items: number; subjects: string;
}

export interface TopicStats {
  subject_id: number; subject: string; topic_id: number; topic: string; weight: number; questions: number; ai: number; new: number; due: number;
  boxes: number[]; mastered: number; practice: number; practice_rate: number | null; exam: number; exam_rate: number | null; answers: number;
  accuracy: number | null; enough_data: boolean; weak: boolean;
}

export interface Stats {
  today: string; weak_below: number; weak_min_answers: number; questions: number; ai: number; reviews: number; due: number; exams: number;
  exams_passed: number; average_grade: number | null; topics: TopicStats[]; weak: TopicStats[];
}

export interface RowReport {
  row: number; status: 'ok' | 'error' | 'duplicate'; errors: string[]; warnings: string[]; subject: string; topic: string; type: string; prompt: string;
  origin: Origin | null;
}

export interface ImportPreview {
  format: string; label: string; total: number; valid: number; invalid: number; duplicates: number; ai: number;
  new_subjects: string[]; new_topics: string[]; rows: RowReport[];
}

export interface ImportResult { imported: number; skipped_invalid: number; skipped_duplicates: number; ai: number; label: string }

export interface QuestionFilter { subject_id?: number | null; topic_id?: number | null; origin?: OriginFilter; kind?: string; search?: string }

export const isDesktop = () => typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

async function invoke<T>(cmd: string, args: Record<string, unknown>): Promise<T> {
  if (isDesktop()) {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke<T>(cmd, args);
  }
  const r = await fetch(`/__bridge/${cmd}`, { method: 'POST', body: JSON.stringify(args) });
  if (!r.ok) throw new Error(`OpenLearn service not reachable (${r.status})`);
  const j = await r.json();
  if ('err' in j) throw new Error(j.err);
  return j.ok as T;
}

const run = <T>(cmd: string, args: Record<string, unknown> = {}) => invoke<T>('run', { cmd, args });

export function localDay(d = new Date()): string {
  const p = (n: number) => String(n).padStart(2, '0');
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}`;
}

export const api = {
  info: () => run<Info>('info'),
  tree: () => run<Subject[]>('tree', { today: localDay() }),
  saveSubject: (name: string, id?: number) => run<number>('subject_save', { id: id ?? null, name }),
  deleteSubject: (id: number) => run<null>('subject_delete', { id }),
  saveTopic: (subject_id: number, name: string, weight: number, id?: number) => run<number>('topic_save', { id: id ?? null, subject_id, name, weight }),
  deleteTopic: (id: number) => run<null>('topic_delete', { id }),
  questions: (f: QuestionFilter) => run<Question[]>('questions', { filter: f }),
  saveQuestion: (q: { id?: number; topic_id: number; prompt: string; answer: Answer; explanation: string; source: string; points: number }) => run<Question>('question_save', { question: q }),
  deleteQuestions: (ids: number[]) => run<number>('question_delete', { ids }),
  queue: (a: { subject_id?: number | null; topic_id?: number | null; origin?: OriginFilter; new_limit?: number }) => run<Queue>('practice_queue', { ...a, today: localDay() }),
  answer: (id: number, response: unknown) => run<Checked>('practice_answer', { id, response, today: localDay() }),
  resetCards: (ids: number[]) => run<number>('practice_reset', { ids }),
  examPlan: (config: ExamConfig) => run<ExamPlan>('exam_plan', { config }),
  examStart: (config: ExamConfig) => run<OpenExam>('exam_start', { config }),
  examSubmit: (id: number, responses: Record<string, unknown>) => run<ExamResult>('exam_submit', { id, responses }),
  examGet: (id: number) => run<ExamResult | OpenExam>('exam_get', { id }),
  exams: () => run<ExamSummary[]>('exams'),
  examDelete: (id: number) => run<null>('exam_delete', { id }),
  stats: () => run<Stats>('stats', { today: localDay() }),
  importPreview: (format: string, content: string, label: string) => run<ImportPreview>('import_preview', { format, content, label }),
  importCommit: (format: string, content: string, label: string, accept_partial: boolean) => run<ImportResult>('import_commit', { format, content, label, accept_partial }),
  exportQuestions: (format: 'json' | 'csv', f: QuestionFilter) => run<{ content: string; count: number; filename: string }>('export', { format, filter: f, today: localDay() }),
  loadExample: () => run<ImportResult>('example_load'),
  saveFile: (name: string, content: string) => invoke<string | null>('save_file', { name, content }),
};
