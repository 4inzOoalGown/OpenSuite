import { useEffect, useMemo, useRef, useState } from 'react';
import { Icon } from '../../suite/icons';
import { desktop, download, isDesktop } from '../../suite/platform';
import { getSettings, moduleSettings, setModuleSettings } from '../../suite/settings';
import { checkReadable, DEFAULT_STYLE, EMPTY, loadImage, makeMatrix, payload, renderCanvas, renderSvg, type Content, type Images, type Kind, type Style } from './qr';

const KINDS: [Kind, string][] = [['link', 'Link'], ['text', 'Text'], ['wlan', 'WLAN'], ['kontakt', 'Kontakt'], ['mail', 'E-Mail'], ['tel', 'Telefon']];
const PRESETS: { name: string; s: Partial<Style> }[] = [
  { name: 'Klassisch', s: { shape: 'quadrat', eye: 'quadrat', fg: '#111418', eyeColor: '#111418', bg: '#ffffff' } },
  { name: 'Weich', s: { shape: 'abgerundet', eye: 'abgerundet', fg: '#1d2b3a', eyeColor: '#1d2b3a', bg: '#ffffff' } },
  { name: 'Punkte', s: { shape: 'punkte', eye: 'rund', fg: '#14213d', eyeColor: '#c2410c', bg: '#ffffff' } },
  { name: 'Kupfer', s: { shape: 'abgerundet', eye: 'abgerundet', fg: '#5b2f12', eyeColor: '#8a4a1d', bg: '#fbf4ec' } },
];

interface Saved { content: Omit<Content, 'pass'>; style: Style }

export default function QrModule() {
  const saved = moduleSettings<Saved>('qr', { content: EMPTY, style: DEFAULT_STYLE });
  const [c, setC] = useState<Content>({ ...EMPTY, ...saved.content, pass: '' }); // WLAN-Passwort wird nie gespeichert
  const [s, setS] = useState<Style>({ ...DEFAULT_STYLE, ...saved.style });
  const [img, setImg] = useState<Images>({});
  const [check, setCheck] = useState<'gut' | 'knapp' | 'nein' | null>(null);
  const [msg, setMsg] = useState('');
  const cv = useRef<HTMLCanvasElement>(null);

  const text = payload(c);
  useEffect(() => {
    const { pass: _p, ...rest } = c;
    setModuleSettings<Saved>('qr', { content: rest, style: s });
  }, [c, s]);

  const mx = useMemo(() => {
    if (!text) return null;
    try { return makeMatrix(text, s, img); } catch { return 'zu-lang' as const; }
  }, [text, s.ec, img.bg, img.logo]);

  useEffect(() => {
    if (!mx || mx === 'zu-lang' || !cv.current) { setCheck(null); return; }
    renderCanvas(cv.current, mx, s, img, 720);
    const t = setTimeout(() => setCheck(checkReadable(mx, s, img, text)), 120);
    return () => clearTimeout(t);
  }, [mx, s, img, text]);

  const up = (p: Partial<Content>) => setC((x) => ({ ...x, ...p }));
  const st = (p: Partial<Style>) => setS((x) => ({ ...x, ...p }));
  const fname = `QR-${{ link: 'Link', text: 'Text', wlan: 'WLAN', kontakt: 'Kontakt', mail: 'Mail', tel: 'Telefon' }[c.kind]}`;

  async function save(kind: 'png' | 'svg', px = 1024) {
    if (!mx || mx === 'zu-lang') return;
    let blob: Blob;
    if (kind === 'svg') blob = new Blob([renderSvg(mx, s, img)], { type: 'image/svg+xml' });
    else {
      const c2 = document.createElement('canvas');
      renderCanvas(c2, mx, s, img, px);
      blob = await new Promise<Blob>((r) => c2.toBlob((b) => r(b!), 'image/png'));
    }
    const name = `${fname}.${kind}`;
    if (isDesktop) {
      const dir = getSettings().outDir || (await desktop!.chooseFolder());
      if (!dir) return;
      const [p] = await desktop!.saveFiles(dir, [{ name, data: new Uint8Array(await blob.arrayBuffer()) }]);
      setMsg(`Gespeichert: ${p}`);
    } else { download(blob, name); setMsg(`${name} heruntergeladen`); }
  }
  async function copy() {
    if (!cv.current) return;
    const b = await new Promise<Blob>((r) => cv.current!.toBlob((x) => r(x!), 'image/png'));
    try { await navigator.clipboard.write([new ClipboardItem({ 'image/png': b })]); setMsg('Bild kopiert, mit Strg+V einfügen'); }
    catch { setMsg('Kopieren nicht möglich, bitte als PNG speichern'); }
  }
  async function pick(which: 'bg' | 'logo', f?: File) {
    if (!f) return;
    try {
      const { img: im, url } = await loadImage(f);
      setImg((x) => (which === 'bg' ? { ...x, bg: im, bgUrl: url } : { ...x, logo: im, logoUrl: url }));
      if (which === 'bg' && s.shape === 'quadrat') st({ shape: 'punkte' });
    } catch (e: any) { setMsg(String(e?.message || e)); }
  }

  const F = (label: string, key: keyof Content, o: { type?: string; ph?: string; area?: boolean } = {}) => (
    <label className="fld"><span>{label}</span>
      {o.area ? <textarea rows={4} value={c[key] as string} placeholder={o.ph} onChange={(e) => up({ [key]: e.target.value } as any)} />
        : <input type={o.type || 'text'} value={c[key] as string} placeholder={o.ph} onChange={(e) => up({ [key]: e.target.value } as any)} />}
    </label>
  );

  return (
    <div className="qr">
      <div className="qr-left">
        <div className="card qr-card">
          <div className="seg wide">{KINDS.map(([k, l]) => <button key={k} className={c.kind === k ? 'on' : ''} onClick={() => up({ kind: k })}>{l}</button>)}</div>
          {c.kind === 'link' && F('Adresse', 'link', { ph: 'www.beispiel.ch' })}
          {c.kind === 'text' && F('Text', 'text', { area: true })}
          {c.kind === 'wlan' && (<>
            {F('Netzwerkname (SSID)', 'ssid')}
            <div className="g2">
              <label className="fld"><span>Verschlüsselung</span><select value={c.sec} onChange={(e) => up({ sec: e.target.value as Content['sec'] })}><option value="WPA">WPA / WPA2 / WPA3</option><option value="WEP">WEP (alt)</option><option value="nopass">Keine</option></select></label>
              {c.sec !== 'nopass' && F('Passwort', 'pass', { type: 'text' })}
            </div>
            <label className="chk"><input type="checkbox" checked={c.hidden} onChange={(e) => up({ hidden: e.target.checked })} /> Verstecktes Netzwerk</label>
            <p className="hint" style={{ margin: 0 }}>Das Passwort wird nicht gespeichert, nur in den Code geschrieben.</p>
          </>)}
          {c.kind === 'kontakt' && (<>
            <div className="g2">{F('Vorname', 'vorname')}{F('Nachname', 'nachname')}</div>
            <div className="g2">{F('Firma', 'firma')}{F('Funktion', 'funktion')}</div>
            <div className="g2">{F('Telefon', 'tel', { type: 'tel' })}{F('Mobile', 'mobile', { type: 'tel' })}</div>
            <div className="g2">{F('E-Mail', 'email', { type: 'email' })}{F('Webseite', 'web')}</div>
            {F('Strasse', 'strasse')}
            <div className="g3">{F('PLZ', 'plz')}{F('Ort', 'ort')}{F('Land', 'land')}</div>
          </>)}
          {c.kind === 'mail' && (<>{F('An', 'mailTo', { type: 'email' })}{F('Betreff', 'mailSubject')}{F('Text', 'mailBody', { area: true })}</>)}
          {c.kind === 'tel' && F('Telefonnummer', 'phone', { type: 'tel', ph: '+41 …' })}
        </div>

        <div className="card qr-card">
          <h3>Gestaltung</h3>
          <div className="presets">{PRESETS.map((p) => <button key={p.name} className="btn sm" onClick={() => st(p.s)}>{p.name}</button>)}</div>
          <div className="g3">
            <label className="fld"><span>Punkte</span><select value={s.shape} onChange={(e) => st({ shape: e.target.value as Style['shape'] })}><option value="quadrat">Quadrate</option><option value="abgerundet">Abgerundet</option><option value="punkte">Runde Punkte</option></select></label>
            <label className="fld"><span>Ecken</span><select value={s.eye} onChange={(e) => st({ eye: e.target.value as Style['eye'] })}><option value="quadrat">Eckig</option><option value="abgerundet">Abgerundet</option><option value="rund">Rund</option></select></label>
            <label className="fld"><span>Fehlerkorrektur</span><select value={s.ec} onChange={(e) => st({ ec: e.target.value as Style['ec'] })}><option value="auto">Automatisch</option><option value="L">L (7 %)</option><option value="M">M (15 %)</option><option value="Q">Q (25 %)</option><option value="H">H (30 %)</option></select></label>
          </div>
          <div className="g3">
            <label className="fld"><span>Code</span><input type="color" value={s.fg} onChange={(e) => st({ fg: e.target.value })} /></label>
            <label className="fld"><span>Ecken</span><input type="color" value={s.eyeColor} onChange={(e) => st({ eyeColor: e.target.value })} /></label>
            <label className="fld"><span>Hintergrund</span><input type="color" value={s.bg} onChange={(e) => st({ bg: e.target.value })} /></label>
          </div>
          <div className="g2">
            <label className="chk"><input type="checkbox" checked={s.transparent} onChange={(e) => st({ transparent: e.target.checked })} /> Hintergrund durchsichtig</label>
            <label className="fld"><span>Rand: {s.margin} Module</span><input type="range" min={0} max={8} value={s.margin} onChange={(e) => st({ margin: +e.target.value })} /></label>
          </div>
        </div>

        <div className="card qr-card">
          <h3>Bild im Code</h3>
          <p className="hint" style={{ margin: 0 }}>Ein Foto oder eine Grafik füllt den Code. Die Punkte liegen darüber und bleiben für das Handy lesbar. Dunkle Bilder mit klaren Flächen wirken am besten.</p>
          <div className="row">
            <label className="btn sm"><Icon name="plus" />{img.bg ? 'Anderes Bild' : 'Bild wählen'}<input type="file" accept="image/*" hidden onChange={(e) => { pick('bg', e.target.files?.[0]); e.target.value = ''; }} /></label>
            {img.bg && <button className="btn sm ghost" onClick={() => setImg((x) => ({ ...x, bg: undefined, bgUrl: undefined }))}><Icon name="x" />Entfernen</button>}
          </div>
          {img.bg && (<div className="g2">
            <label className="fld"><span>Punktgrösse: {Math.round(s.dot * 100)} %</span><input type="range" min={0.25} max={0.8} step={0.01} value={s.dot} onChange={(e) => st({ dot: +e.target.value })} /></label>
            <label className="fld"><span>Bild aufhellen: {Math.round(s.lighten * 100)} %</span><input type="range" min={0} max={0.6} step={0.01} value={s.lighten} onChange={(e) => st({ lighten: +e.target.value })} /></label>
          </div>)}
          <h3 style={{ marginTop: 6 }}>Logo in der Mitte</h3>
          <div className="row">
            <label className="btn sm"><Icon name="plus" />{img.logo ? 'Anderes Logo' : 'Logo wählen'}<input type="file" accept="image/*" hidden onChange={(e) => { pick('logo', e.target.files?.[0]); e.target.value = ''; }} /></label>
            {img.logo && <button className="btn sm ghost" onClick={() => setImg((x) => ({ ...x, logo: undefined, logoUrl: undefined }))}><Icon name="x" />Entfernen</button>}
          </div>
          {img.logo && (<div className="g2">
            <label className="fld"><span>Logo-Grösse: {Math.round(s.logoSize * 100)} %</span><input type="range" min={0.1} max={0.3} step={0.01} value={s.logoSize} onChange={(e) => st({ logoSize: +e.target.value })} /></label>
            <label className="chk"><input type="checkbox" checked={s.logoPad} onChange={(e) => st({ logoPad: e.target.checked })} /> Fläche hinter dem Logo</label>
          </div>)}
        </div>
      </div>

      <aside className="qr-right">
        <div className="card qr-prev">
          <div className={'qr-canvas' + (s.transparent ? ' checker' : '')}>
            {mx && mx !== 'zu-lang' ? <canvas ref={cv} /> : <p className="muted">{mx === 'zu-lang' ? 'Zu viel Inhalt für einen QR-Code.' : 'Inhalt eingeben, dann erscheint hier der Code.'}</p>}
          </div>
          {mx && mx !== 'zu-lang' && (<>
            <div className={'qr-check ' + (check || '')}>
              {check === 'gut' && <>✓ Gut lesbar</>}
              {check === 'knapp' && <>⚠ Knapp lesbar: Punkte grösser, Bild aufhellen oder mehr Kontrast</>}
              {check === 'nein' && <>✕ Nicht lesbar: mehr Kontrast, grössere Punkte oder kleineres Logo</>}
              {!check && <>Wird geprüft …</>}
            </div>
            <p className="hint" style={{ margin: '0 0 2px' }}>Version {mx.version}, {mx.n}×{mx.n} Module, Fehlerkorrektur {mx.ec}. Vor dem Druck mit dem Handy testen.</p>
            <div className="row">
              <button className="btn pri" onClick={() => save('png', 1024)}><Icon name="download" />PNG</button>
              <button className="btn" onClick={() => save('png', 2048)}>PNG gross</button>
              <button className="btn" onClick={() => save('svg')}>SVG</button>
              <button className="btn ghost" onClick={copy}>Kopieren</button>
            </div>
          </>)}
          {msg && <p className="hint" style={{ margin: 0 }}>{msg}</p>}
        </div>
      </aside>
    </div>
  );
}
