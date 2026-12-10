import katex from 'katex';
import 'katex/dist/katex.min.css';
import { Fragment, useMemo } from 'react';

export type Seg = { kind: 'text'; text: string } | { kind: 'math'; tex: string; display: boolean };

const isSpace = (c: string | undefined) => c === undefined || /\s/.test(c);

function closing(s: string, from: number, display: boolean): number {
  for (let j = from; j < s.length; j++) {
    if (s[j] === '\\') { j++; continue; }
    if (display) {
      if (s[j] === '$' && s[j + 1] === '$') return j;
    } else if (s[j] === '$') {
      if (!isSpace(s[j - 1]) && !/[0-9]/.test(s[j + 1] ?? '')) return j;
    } else if (s[j] === '\n' && s[j + 1] === '\n') return -1;
  }
  return -1;
}

export function segments(s: string): Seg[] {
  const out: Seg[] = [];
  let text = '';
  let i = 0;
  const flush = () => { if (text) out.push({ kind: 'text', text }); text = ''; };
  while (i < s.length) {
    const c = s[i];
    if (c === '\\' && s[i + 1] === '$') { text += '$'; i += 2; continue; }
    if (c === '$') {
      const display = s[i + 1] === '$';
      const start = i + (display ? 2 : 1);
      if (!display && isSpace(s[start])) { text += c; i++; continue; }
      const end = closing(s, start, display);
      const tex = end > 0 ? s.slice(start, end) : '';
      if (end > 0 && tex.trim()) {
        flush();
        out.push({ kind: 'math', tex, display });
        i = end + (display ? 2 : 1);
        continue;
      }
      text += display ? '$$' : '$';
      i = start;
      continue;
    }
    text += c;
    i++;
  }
  flush();
  return out;
}

export function renderTex(tex: string, display: boolean): string {
  return katex.renderToString(tex, {
    displayMode: display, throwOnError: false, trust: false, strict: 'ignore', maxSize: 50, maxExpand: 1000, output: 'htmlAndMathml',
  });
}

export function hasMath(s: string | null | undefined): boolean {
  return !!s && segments(s).some((x) => x.kind === 'math');
}

export function Rich({ text }: { text: string | null | undefined }) {
  const segs = useMemo(() => segments(text ?? ''), [text]);
  if (!segs.some((x) => x.kind === 'math')) return <>{segs.map((x) => (x.kind === 'text' ? x.text : '')).join('')}</>;
  return (
    <>
      {segs.map((x, i) => x.kind === 'text'
        ? <Fragment key={i}>{x.text}</Fragment>
        : <span key={i} className={x.display ? 'ol-math-block' : 'ol-math'} data-tex={x.tex} dangerouslySetInnerHTML={{ __html: renderTex(x.tex, x.display) }} />)}
    </>
  );
}
