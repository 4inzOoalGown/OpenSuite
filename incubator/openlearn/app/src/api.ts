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

export interface SourceRef { title: string; sha256: string; page: number; excerpt: string }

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
  images: string[];
  reference: SourceRef | null;
  keep_order: boolean;
  card?: { box: number; due: string | null; stability?: number | null; retrievability?: number | null };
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
  images?: string[];
  pos?: number;
  factor?: number;
  order?: number[] | null;
  card?: { box: number; due: string | null; new: boolean; stability?: number | null; retrievability?: number | null };
  mistake?: { wrong: number; streak: number; target: number };
}

export interface Topic { id: number; subject_id: number; name: string; weight: number; factor: number; questions: number; ai: number; due: number; new: number }
export interface Subject { id: number; name: string; topics: Topic[] }

export interface Info {
  version: string; data: string; db: string; algorithm: string; intervals: number[]; steps: number[]; pass: number;
  default_count: number; max_count: number; weak_below: number; weak_min_answers: number; fsrs: string; schema: number;
  max_image_bytes: number; max_images: number; max_pdf_bytes: number; heartbeat_gap_ms: number; grace_ms: number;
}

export type SchedulerName = 'fsrs' | 'leitner';
export interface DbSettings { scheduler: SchedulerName; retention: number; repeat_target: number; shuffle_choices: boolean; fsrs: string; migrated_from: number | null }

export type PracticeMode = 'due' | 'mistakes';

export interface Queue {
  mode: PracticeMode; algorithm: string; scheduler: SchedulerName; intervals: number[]; today: string; due_total: number; new_total: number; later: number;
  next_due: string | null; mistakes_total: number; repeat_target: number; questions: PublicQuestion[];
}

export interface Checked {
  id: number; mode: 'practice' | 'mistakes'; correct: boolean; expected: string; answer: Answer; explanation: string; source: string; origin: Origin;
  reference: SourceRef | null; images: string[]; scheduler: SchedulerName; scheduled: boolean;
  box_before: number; box_after: number; due: string | null; interval: number | null; leitner_due: string | null;
  fsrs: { stability: number; difficulty: number; due: string } | null;
  mistake: { wrong: number; streak: number; target: number; cleared: boolean } | null;
}

export interface ExamConfig {
  count: number; subject_id: number | null; weights: Record<string, number>; origin: OriginFilter; time_limit_min: number | null; step: Step; seed?: number;
  topic_ids: number[] | null; factors: Record<string, number>; shuffle?: boolean; partial: boolean;
}

export interface ExamPlan { count: number; drawn: number; topics: { topic_id: number; name: string; weight: number; factor: number; available: number; drawn: number }[] }

export interface OpenExam {
  id: number; status: 'open' | 'abandoned'; state: 'in_progress' | 'abandoned'; started: number; abandoned: number | null; time_limit_s: number | null; step: number; partial: boolean;
  requested: number; count: number; available?: number; active_ms: number; remaining_ms: number | null; current_pos: number; revision: number;
  answered: number; responses: Record<string, unknown>; saved_at: Record<string, number>; server_now: number; questions: PublicQuestion[];
}

export interface SavedAnswer { id: number; pos: number; saved: boolean; saved_at: number; response: unknown; revision: number; answered: number; active_ms: number; remaining_ms: number | null }
export interface Tick { id: number; state: string; active_ms: number; remaining_ms: number | null }
export interface Unfinished { id: number; started: number; count: number; time_limit_s: number | null; active_ms: number; remaining_ms: number | null; last_seen: number | null; current_pos: number; answered: number; subjects: string }

export interface ResultItem {
  pos: number; question_id: number; subject: string; topic: string; prompt: string; answer: PublicAnswer; response: unknown; answered: boolean;
  response_display: string; correct_display: string; correct: boolean; awarded: number; points: number; base_points: number; factor: number; ms: number | null;
  explanation: string; source: string; origin: Origin; reference: SourceRef | null; images: string[]; order: number[] | null; correct_choices: number[] | null;
}

export interface ExamResult {
  id: number; status: 'submitted'; state: 'submitted'; started: number; finished: number; duration_ms: number; wall_ms: number; time_limit_s: number | null; timed_out: boolean;
  weighted: boolean; partial: boolean; already_submitted?: boolean;
  step: number; requested: number; count: number; points: number; max: number; raw: number; grade: number; passed: boolean; formula: string;
  ai_items: number; items: ResultItem[]; topics: { subject: string; topic: string; count: number; correct: number; points: number; max: number }[];
}

export interface ExamSummary {
  id: number; started: number; finished: number | null; status: 'open' | 'submitted' | 'abandoned'; state: 'in_progress' | 'submitted' | 'abandoned'; count: number;
  requested: number; points: number | null; max: number | null; grade: number | null; passed: boolean | null; timed_out: boolean; time_limit_s: number | null; step: number;
  ai_items: number; subjects: string; active_ms: number; answered: number; partial: boolean;
}

export interface TopicStats {
  subject_id: number; subject: string; topic_id: number; topic: string; weight: number; questions: number; ai: number; new: number; due: number;
  boxes: number[]; mastered: number; practice: number; practice_rate: number | null; exam: number; exam_rate: number | null; answers: number;
  accuracy: number | null; enough_data: boolean; weak: boolean; factor: number; avg_ms: number | null; timed_answers: number; recall: number | null;
  mistakes: number; weeks: Week[];
}

export interface Week { start: string; answers: number; correct: number; rate: number | null }

export interface Stats {
  today: string; scheduler: SchedulerName; algorithm: string; weak_below: number; weak_min_answers: number; repeat_target: number; questions: number; ai: number;
  reviews: number; due: number; mistakes: number; exams: number; exams_passed: number; average_grade: number | null; avg_ms: number | null; weeks: Week[];
  topics: TopicStats[]; weak: TopicStats[];
}

export interface DocInfo { id: number; sha256: string; title: string; file_name: string; pages: number; size: number; imported: number; questions: number; pages_with_text: number; existing?: boolean }
export interface DocPage extends DocInfo { page: number; text: string }
export interface Attachment { sha256: string; mime: string; size: number; name: string; data_url?: string }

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
  saveTopic: (subject_id: number, name: string, weight: number, id?: number, factor?: number) => run<number>('topic_save', { id: id ?? null, subject_id, name, weight, factor: factor ?? null }),
  deleteTopic: (id: number) => run<null>('topic_delete', { id }),
  questions: (f: QuestionFilter) => run<Question[]>('questions', { filter: f, today: localDay() }),
  saveQuestion: (q: { id?: number; topic_id: number; prompt: string; answer: Answer; explanation: string; source: string; points: number; images: string[]; reference: SourceRef | null; keep_order: boolean }) => run<Question>('question_save', { question: q }),
  deleteQuestions: (ids: number[]) => run<number>('question_delete', { ids }),
  queue: (a: { subject_id?: number | null; topic_id?: number | null; origin?: OriginFilter; new_limit?: number; mode?: PracticeMode }) => run<Queue>('practice_queue', { ...a, today: localDay() }),
  answer: (id: number, response: unknown, ms: number | null, mode: 'practice' | 'mistakes') => run<Checked>('practice_answer', { id, response, today: localDay(), ms, mode }),
  resetCards: (ids: number[]) => run<number>('practice_reset', { ids }),
  examPlan: (config: ExamConfig) => run<ExamPlan>('exam_plan', { config }),
  examStart: (config: ExamConfig) => run<OpenExam>('exam_start', { config }),
  examSubmit: (id: number) => run<ExamResult>('exam_submit', { id, today: localDay() }),
  examAnswer: (id: number, pos: number, response: unknown, view: number) => run<SavedAnswer>('exam_answer', { id, pos, response, view }),
  examTick: (id: number, view: number) => run<Tick>('exam_tick', { id, view }),
  examResume: (id: number) => run<OpenExam | ExamResult>('exam_resume', { id }),
  examAbandon: (id: number) => run<OpenExam>('exam_abandon', { id }),
  examsUnfinished: () => run<Unfinished[]>('exams_unfinished'),
  examGet: (id: number) => run<ExamResult | OpenExam>('exam_get', { id }),
  exams: () => run<ExamSummary[]>('exams'),
  examDelete: (id: number) => run<null>('exam_delete', { id }),
  stats: () => run<Stats>('stats', { today: localDay() }),
  importPreview: (format: string, content: string, label: string) => run<ImportPreview>('import_preview', { format, content, label }),
  importCommit: (format: string, content: string, label: string, accept_partial: boolean) => run<ImportResult>('import_commit', { format, content, label, accept_partial }),
  exportQuestions: (format: 'json' | 'csv', f: QuestionFilter) => run<{ content: string; count: number; filename: string }>('export', { format, filter: f, today: localDay() }),
  loadExample: () => run<ImportResult>('example_load'),
  settingsGet: () => run<DbSettings>('settings_get'),
  settingsSet: (s: Partial<Pick<DbSettings, 'scheduler' | 'retention' | 'repeat_target' | 'shuffle_choices'>>) => run<DbSettings>('settings_set', s),
  attachmentAdd: (name: string, data: string) => run<Attachment>('attachment_add', { name, data }),
  attachmentGet: (sha256: string) => run<Attachment>('attachment_get', { sha256 }),
  documentImport: (name: string, data: string, title?: string) => run<DocInfo>('document_import', { name, data, title: title || null }),
  documents: () => run<DocInfo[]>('documents'),
  documentPage: (id: number, page: number) => run<DocPage>('document_page', { id, page }),
  documentDelete: (id: number) => run<null>('document_delete', { id }),
  saveFile: (name: string, content: string) => invoke<string | null>('save_file', { name, content }),
};
