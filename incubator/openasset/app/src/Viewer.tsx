import { useEffect, useRef, useState } from 'react';
import { api, type Asset, type Preview } from './api';
import type { Tr } from './i18n';
import { base64ToBytes, fmtBytes, type Locale } from './model';
import { Icon } from './ui';

export const AUTO_PREVIEW = 8 * 1024 * 1024;

export function ImageViewer({ src, t, alt }: { src: string; t: Tr; alt: string }) {
  const box = useRef<HTMLDivElement>(null);
  const [nat, setNat] = useState<{ w: number; h: number } | null>(null);
  const [zoom, setZoom] = useState<number | 'fit'>('fit');
  const [pan, setPan] = useState({ x: 0, y: 0 });
  const [err, setErr] = useState(false);
  const [boxSize, setBoxSize] = useState({ w: 1, h: 1 });
  const img = useRef<HTMLImageElement>(null);
  useEffect(() => {
    const el = img.current;
    if (el?.complete && el.naturalWidth) setNat({ w: el.naturalWidth, h: el.naturalHeight });
  }, []);
  useEffect(() => {
    const el = box.current;
    if (!el) return;
    const ro = new ResizeObserver(() => setBoxSize({ w: el.clientWidth || 1, h: el.clientHeight || 1 }));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);
  const fit = nat ? Math.min(1, boxSize.w / nat.w, boxSize.h / nat.h) : 1;
  const scale = zoom === 'fit' ? fit : zoom;
  const set = (z: number) => { setZoom(Math.max(0.05, Math.min(32, z))); };
  const onWheel = (e: React.WheelEvent) => { e.preventDefault(); set(scale * (e.deltaY < 0 ? 1.25 : 0.8)); };
  const onDown = (e: React.PointerEvent) => {
    if (zoom === 'fit') return;
    const sx = e.clientX - pan.x;
    const sy = e.clientY - pan.y;
    const el = e.currentTarget as HTMLElement;
    el.setPointerCapture(e.pointerId);
    const move = (ev: PointerEvent) => setPan({ x: ev.clientX - sx, y: ev.clientY - sy });
    const up = () => { el.removeEventListener('pointermove', move); el.removeEventListener('pointerup', up); };
    el.addEventListener('pointermove', move);
    el.addEventListener('pointerup', up);
  };
  if (err) return <div className="oa-preview-error" role="alert"><Icon name="alert" /><span>{t('pv.imageFailed')}</span></div>;
  return (
    <div className="oa-imgview">
      <div className="oa-imgbox" ref={box} onWheel={onWheel} onPointerDown={onDown} onDoubleClick={() => { setZoom(zoom === 'fit' ? 1 : 'fit'); setPan({ x: 0, y: 0 }); }}>
        <img ref={img} src={src} alt={alt} draggable={false} onLoad={(e) => setNat({ w: e.currentTarget.naturalWidth, h: e.currentTarget.naturalHeight })} onError={() => setErr(true)}
          style={nat ? { width: nat.w * scale, height: nat.h * scale, transform: `translate(${pan.x}px, ${pan.y}px)` } : { visibility: 'hidden' }} />
      </div>
      <div className="oa-viewbar">
        <button className="ou-icon-btn" aria-label={t('pv.zoomOut')} title={t('pv.zoomOut')} onClick={() => set(scale * 0.8)}>−</button>
        <span className="oa-zoom" data-testid="zoom">{Math.round(scale * 100)} %</span>
        <button className="ou-icon-btn" aria-label={t('pv.zoomIn')} title={t('pv.zoomIn')} onClick={() => set(scale * 1.25)}>+</button>
        <button className="ou-btn ou-ghost oa-small" aria-pressed={zoom === 'fit'} onClick={() => { setZoom('fit'); setPan({ x: 0, y: 0 }); }}>{t('pv.fit')}</button>
        <button className="ou-btn ou-ghost oa-small" aria-pressed={zoom === 1} onClick={() => { setZoom(1); setPan({ x: 0, y: 0 }); }}>100 %</button>
        {nat && <span className="ou-muted oa-natsize">{nat.w} × {nat.h}</span>}
      </div>
    </div>
  );
}

export function AudioPlayer({ src, wave, t }: { src: string; wave?: string; t: Tr }) {
  const [err, setErr] = useState<string | null>(null);
  useEffect(() => setErr(null), [src]);
  return (
    <div className="oa-audio">
      {wave && <img className="oa-wave" src={wave} alt="" />}
      <audio controls preload="metadata" src={src} data-testid="audio"
        onError={(e) => {
          const c = e.currentTarget.error?.code;
          setErr(c === 4 ? t('pv.audioUnsupported') : c === 3 ? t('pv.audioDecode') : t('pv.audioFailed'));
        }} />
      {err && <p className="ou-inline-msg ou-warn" role="alert">{err}</p>}
    </div>
  );
}

export function ModelViewer({ data, format, t }: { data: string; format: string; t: Tr }) {
  const host = useRef<HTMLDivElement>(null);
  const [err, setErr] = useState<string | null>(null);
  const [stats, setStats] = useState<string>('');
  useEffect(() => {
    let disposed = false;
    let cleanup = () => {};
    setErr(null);
    (async () => {
      try {
        const THREE = await import('three');
        const { OrbitControls } = await import('three/examples/jsm/controls/OrbitControls.js');
        const el = host.current;
        if (!el || disposed) return;
        const canvas = document.createElement('canvas');
        const gl = canvas.getContext('webgl2') ?? canvas.getContext('webgl');
        if (!gl) throw new Error(t('pv.noWebgl'));
        const renderer = new THREE.WebGLRenderer({ canvas, context: gl as WebGL2RenderingContext, antialias: true, alpha: true });
        renderer.setPixelRatio(Math.min(2, window.devicePixelRatio || 1));
        el.appendChild(canvas);
        const scene = new THREE.Scene();
        scene.add(new THREE.HemisphereLight(0xffffff, 0x445566, 1.6));
        const sun = new THREE.DirectionalLight(0xffffff, 1.8);
        sun.position.set(3, 5, 4);
        scene.add(sun);
        const camera = new THREE.PerspectiveCamera(45, 1, 0.01, 1e6);
        const controls = new OrbitControls(camera, canvas);
        const bytes = base64ToBytes(data);
        const buf = bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + bytes.byteLength) as ArrayBuffer;
        const mat = new THREE.MeshStandardMaterial({ color: 0x9aa7bd, flatShading: true, side: THREE.DoubleSide, roughness: 0.75 });
        let root: import('three').Object3D;
        if (format === 'stl') {
          const { STLLoader } = await import('three/examples/jsm/loaders/STLLoader.js');
          root = new THREE.Mesh(new STLLoader().parse(buf), mat);
          root.rotation.x = -Math.PI / 2;
        } else if (format === 'obj') {
          const { OBJLoader } = await import('three/examples/jsm/loaders/OBJLoader.js');
          root = new OBJLoader().parse(new TextDecoder().decode(bytes));
          root.traverse((o) => { if ((o as import('three').Mesh).isMesh) (o as import('three').Mesh).material = mat; });
        } else {
          const { GLTFLoader } = await import('three/examples/jsm/loaders/GLTFLoader.js');
          const g = await new Promise<{ scene: import('three').Group }>((res, rej) => new GLTFLoader().parse(buf, '', res, rej));
          root = g.scene;
        }
        if (disposed) { renderer.dispose(); return; }
        scene.add(root);
        let tris = 0;
        root.traverse((o) => {
          const m = o as import('three').Mesh;
          if (m.isMesh && m.geometry) tris += (m.geometry.index ? m.geometry.index.count : m.geometry.attributes.position.count) / 3;
        });
        setStats(`${Math.round(tris)}`);
        const box = new THREE.Box3().setFromObject(root);
        const size = box.getSize(new THREE.Vector3());
        const center = box.getCenter(new THREE.Vector3());
        const r = Math.max(size.x, size.y, size.z, 1e-6);
        camera.position.copy(center).add(new THREE.Vector3(r * 1.1, r * 0.8, r * 1.4));
        camera.near = r / 1000;
        camera.far = r * 1000;
        camera.updateProjectionMatrix();
        controls.target.copy(center);
        controls.update();
        let raf = 0;
        const resize = () => {
          const w = el.clientWidth || 1;
          const h = el.clientHeight || 1;
          renderer.setSize(w, h, false);
          canvas.style.width = '100%';
          canvas.style.height = '100%';
          camera.aspect = w / h;
          camera.updateProjectionMatrix();
        };
        const ro = new ResizeObserver(resize);
        ro.observe(el);
        resize();
        const loop = () => { controls.update(); renderer.render(scene, camera); raf = requestAnimationFrame(loop); };
        loop();
        el.dataset.rendered = 'true';
        cleanup = () => {
          cancelAnimationFrame(raf);
          ro.disconnect();
          controls.dispose();
          renderer.dispose();
          mat.dispose();
          canvas.remove();
          delete el.dataset.rendered;
        };
      } catch (e) {
        if (!disposed) setErr(String((e as Error)?.message ?? e));
      }
    })();
    return () => { disposed = true; cleanup(); };
  }, [data, format, t]);
  return (
    <div className="oa-model">
      <div className="oa-modelbox" ref={host} data-testid="model-viewer" />
      {err ? <p className="ou-inline-msg ou-warn" role="alert">{t('pv.modelFailed', { e: err })}</p>
        : <div className="oa-viewbar"><span className="ou-muted">{t('pv.orbit')}</span>{stats && <span className="ou-muted oa-natsize">{t('pv.trisShown', { n: stats })}</span>}</div>}
    </div>
  );
}

export function PreviewPane({ asset, t, tErr, locale, thumb, large }: { asset: Asset; t: Tr; tErr: (e: unknown) => string; locale: Locale; thumb?: string; large?: boolean }) {
  const [p, setP] = useState<Preview | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);
  const [wanted, setWanted] = useState(false);
  const auto = asset.size <= AUTO_PREVIEW || large;
  useEffect(() => { setP(null); setErr(null); setWanted(false); }, [asset.id, asset.hash]);
  useEffect(() => {
    if (asset.status === 'missing' || asset.status === 'unreadable') return;
    if (!auto && !wanted) return;
    let off = false;
    setLoading(true);
    api.preview(asset.id).then((r) => { if (!off) setP(r); }).catch((e) => { if (!off) setErr(tErr(e)); }).finally(() => { if (!off) setLoading(false); });
    return () => { off = true; };
  }, [asset.id, asset.hash, asset.status, auto, wanted, tErr]);
  if (asset.status === 'missing') return <div className="oa-preview-error" role="alert"><Icon name="alert" /><span>{t('pv.missing')}</span></div>;
  if (asset.status === 'unreadable') return <div className="oa-preview-error" role="alert"><Icon name="alert" /><span>{t('pv.unreadable', { e: asset.error ?? '' })}</span></div>;
  if (err) return <div className="oa-preview-error" role="alert"><Icon name="alert" /><span>{t('pv.failed', { e: err })}</span></div>;
  if (!auto && !wanted) {
    return (
      <div className="oa-preview-wait">
        {thumb && <img src={thumb} alt="" />}
        <button className="ou-btn" onClick={() => setWanted(true)}>{t('pv.load', { s: fmtBytes(asset.size, locale) })}</button>
      </div>
    );
  }
  if (loading || !p) return <div className="oa-preview-wait"><span className="ou-spinner" /><span>{t('pv.loading')}</span></div>;
  if (p.kind === 'image') {
    return (
      <>
        <ImageViewer key={p.data} src={p.data} t={t} alt={asset.name} />
        {p.converted && <p className="oa-pv-note ou-muted">{t('pv.converted')}</p>}
      </>
    );
  }
  if (p.kind === 'audio') return <AudioPlayer src={p.data} wave={thumb} t={t} />;
  return <ModelViewer data={p.base64} format={p.format} t={t} />;
}
