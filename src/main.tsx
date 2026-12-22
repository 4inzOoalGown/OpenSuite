import { createRoot } from 'react-dom/client';
import { Shell } from './suite/Shell';
import { applyTheme, getSettings } from './suite/settings';
import '@fontsource/barlow/400.css';
import '@fontsource/barlow/500.css';
import '@fontsource/barlow/600.css';
import '@fontsource/barlow-semi-condensed/600.css';
import '@fontsource/barlow-semi-condensed/700.css';
import './suite/theme.css';

applyTheme(getSettings().theme);
// Selbsttest der Desktop-App (electron . --selftest): Umwandler für das Testskript bereitstellen
if (location.search.includes('selftest')) {
  import('./modules/convert/engine').then((m) => { (window as any).__engine = m; });
  (window as any).__scanTest = () => import('./modules/scan/testimages').then((m) => m.renderTestPhotos());
  (window as any).__extra = { types: () => import('./modules/convert/engine/types'), heic: () => import('./modules/shared/heic'), report: () => import('./modules/photos/report'), cad: () => import('./modules/convert/engine/cad'), board: () => import('./modules/board/model'), route: () => import('./modules/route/model'), routePlans: () => import('./modules/route/plans'), ifc: () => import('./modules/bim/ifc'), site: () => import('./modules/site/store'), siteReport: () => import('./modules/site/report'), knx: () => import('./modules/knx/model'), zip: () => import('jszip') };
}
createRoot(document.getElementById('root')!).render(<Shell />);

// Web-App: offline nutzbar und installierbar (nicht in der Desktop-App, nicht beim Entwickeln)
declare const __APP_VERSION__: string;
declare const __BUILD__: string;
if ('serviceWorker' in navigator && import.meta.env.PROD && (location.protocol === 'https:' || location.hostname === 'localhost') && !(window as any).opensuite) {
  navigator.serviceWorker.register(`./sw.js?v=${__APP_VERSION__}-${__BUILD__}`).catch(() => { /* ohne Offline-Betrieb weiter */ });
}
