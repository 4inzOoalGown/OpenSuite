import { useEffect, useState } from 'react';
import { api, type Live, type OverlayCfg } from './api';
import { MiniGraph } from './graph';
import { initialLang, translate, type Key, type Tr } from './i18n';
import { fmtBytes, fmtOpt, type Locale } from './model';

export function metricValue(m: string, live: Live | null, t: Tr, locale: Locale): { text: string; reason?: string } {
  if (!live) return { text: '–' };
  const s = live.telemetry.sample;
  const un = (k: string) => ({ text: t('na'), reason: live.telemetry.unavailable[k] });
  switch (m) {
    case 'fps': return { text: live.fps != null ? fmtOpt(live.fps, locale, 0) : '–' };
    case 'frametime': return { text: live.frametime != null ? `${fmtOpt(live.frametime, locale, 1)} ms` : '–' };
    case 'low1': return { text: live.low1 != null ? fmtOpt(live.low1, locale, 0) : '–' };
    case 'cpu': return s.cpu != null ? { text: `${fmtOpt(s.cpu, locale, 0)} %` } : un('cpu');
    case 'gpu_util': return s.gpu_util != null ? { text: `${fmtOpt(s.gpu_util, locale, 0)} %` } : un('gpu_util');
    case 'vram': return s.vram_used != null ? { text: s.vram_total ? `${fmtBytes(s.vram_used, locale)} / ${fmtBytes(s.vram_total, locale)}` : fmtBytes(s.vram_used, locale) } : un('vram');
    case 'ram': return s.ram_used != null ? { text: s.ram_total ? `${fmtBytes(s.ram_used, locale)} / ${fmtBytes(s.ram_total, locale)}` : fmtBytes(s.ram_used, locale) } : un('ram');
    case 'cpu_temp': return s.cpu_temp != null ? { text: `${fmtOpt(s.cpu_temp, locale, 0)} °C` } : un('cpu_temp');
    case 'gpu_temp': return s.gpu_temp != null ? { text: `${fmtOpt(s.gpu_temp, locale, 0)} °C` } : un('gpu_temp');
    default: return { text: '' };
  }
}

export function OverlayPanel({ cfg, live, t, locale, moving, dragLabel }: { cfg: OverlayCfg; live: Live | null; t: Tr; locale: Locale; moving?: boolean; dragLabel?: string }) {
  const font = cfg.font_size;
  const rows = cfg.metrics.filter((m) => m !== 'graph');
  return (
    <div className={`of-overlay${moving ? ' of-moving' : ''}`} data-tauri-drag-region={moving ? true : undefined}
      style={{ fontSize: font, background: `rgba(12, 14, 18, ${cfg.opacity})`, width: font * 15 }}>
      {moving && <div className="of-overlay-drag" data-tauri-drag-region>{dragLabel}</div>}
      {rows.map((m) => {
        const v = metricValue(m, live, t, locale);
        return (
          <div key={m} className="of-ov-row" data-metric={m} title={v.reason} data-tauri-drag-region={moving ? true : undefined}>
            <span>{t(`metric.${m}` as Key)}</span><b>{v.text}</b>
          </div>
        );
      })}
      {cfg.metrics.includes('graph') && <MiniGraph ft={live?.recent ?? []} color="#7fd1ff" width={font * 15 - 16} height={Math.round(font * 3.4)} />}
    </div>
  );
}

export function OverlayApp() {
  const [lang] = useState(initialLang);
  const t: Tr = (k, v) => translate(lang, k, v);
  const locale: Locale = lang === 'de' ? 'de-CH' : 'en-GB';
  const [cfg, setCfg] = useState<OverlayCfg | null>(null);
  const [moving, setMoving] = useState(false);
  const [live, setLive] = useState<Live | null>(null);
  useEffect(() => {
    document.documentElement.classList.add('of-overlay-doc');
    let stop = false;
    const tick = async () => {
      try { setLive(await api.live(3000)); } catch { /* next tick */ }
      if (!stop) setTimeout(tick, 250);
    };
    const state = async () => {
      try { const s = await api.overlayState(); setCfg(s.config); setMoving(s.move_mode); } catch { /* next tick */ }
      if (!stop) setTimeout(state, 1000);
    };
    void tick();
    void state();
    return () => { stop = true; };
  }, []);
  if (!cfg) return null;
  return <OverlayPanel cfg={cfg} live={live} t={t} locale={locale} moving={moving} dragLabel={t('ov.drag')} />;
}
