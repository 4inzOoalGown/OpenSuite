import { describe, expect, it } from 'vitest';
import { hasMath, renderTex, segments } from './math';

describe('formula segments', () => {
  it('splits inline and block math', () => {
    expect(segments('Area $A = \\pi r^2$ and $$E = mc^2$$ done')).toEqual([
      { kind: 'text', text: 'Area ' },
      { kind: 'math', tex: 'A = \\pi r^2', display: false },
      { kind: 'text', text: ' and ' },
      { kind: 'math', tex: 'E = mc^2', display: true },
      { kind: 'text', text: ' done' },
    ]);
  });

  it('leaves prices, escaped and unclosed dollars as text', () => {
    expect(segments('It costs $5 and $10.')).toEqual([{ kind: 'text', text: 'It costs $5 and $10.' }]);
    expect(segments('Pay \\$3 now')).toEqual([{ kind: 'text', text: 'Pay $3 now' }]);
    expect(segments('one $x')).toEqual([{ kind: 'text', text: 'one $x' }]);
    expect(hasMath('$ x $')).toBe(false);
    expect(hasMath('$x$')).toBe(true);
  });

  it('keeps HTML in text segments as plain text', () => {
    const s = segments('<img src=x onerror=alert(1)> $x$');
    expect(s[0]).toEqual({ kind: 'text', text: '<img src=x onerror=alert(1)> ' });
  });
});

describe('KaTeX rendering', () => {
  it('renders math as KaTeX markup', () => {
    const h = renderTex('\\frac{a}{b}', false);
    expect(h).toContain('class="katex"');
    expect(h).toContain('<math');
  });

  it('never passes raw HTML or links through', () => {
    for (const tex of ['<script>alert(1)</script>', '\\href{javascript:alert(1)}{x}', '\\url{javascript:alert(1)}', '\\htmlClass{x}{y}', '\\includegraphics{http://x/y.png}']) {
      const h = renderTex(tex, false);
      expect(h).not.toMatch(/<script/i);
      expect(h).not.toMatch(/href=/i);
      expect(h).not.toMatch(/<img/i);
    }
    expect(renderTex('\\frac{', true)).toContain('katex-error');
  });
});
