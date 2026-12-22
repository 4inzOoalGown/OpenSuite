import { createContext, useContext } from 'react';
import type { Change, ExportKind, Info, Issue, Sheet, Snapshot } from './api';
import type { Tr } from './i18n';
import type { Index, Locale, Sel, View } from './model';
import type { ConfirmSpec } from './ui';

export type Notify = (kind: 'ok' | 'warn' | 'error' | 'info', title: string, text?: string) => void;

export interface ExportAsk { kinds?: ExportKind[]; sheet?: Sheet }

export interface Ctx {
  t: Tr;
  lang: 'en' | 'de';
  locale: Locale;
  snap: Snapshot;
  ix: Index;
  sel: Sel;
  setSel: (s: Sel) => void;
  go: (v: View, s?: Sel) => void;
  run: <T>(p: Promise<Change<T>>, done?: string) => Promise<Change<T> | null>;
  toast: Notify;
  fail: (e: unknown) => void;
  openExport: (ask: ExportAsk) => void;
  confirm: (c: ConfirmSpec) => void;
  num: (n: number, d?: number) => string;
  issueText: (i: Issue) => string;
  tErr: (e: unknown) => string;
  info: Info | null;
}

export const AppCtx = createContext<Ctx | null>(null);

export function useApp(): Ctx {
  const c = useContext(AppCtx);
  if (!c) throw new Error('no app context');
  return c;
}
