import { createRoot } from 'react-dom/client';
import { Shell } from './suite/Shell';
import { applyTheme, getSettings } from './suite/settings';
import './suite/theme.css';

applyTheme(getSettings().theme);
// Selbsttest der Desktop-App (electron . --selftest): Umwandler für das Testskript bereitstellen
if (location.search.includes('selftest')) {
  import('./modules/convert/engine').then((m) => { (window as any).__engine = m; });
  (window as any).__scanTest = () => import('./modules/scan/testimages').then((m) => m.renderTestPhotos());
}
createRoot(document.getElementById('root')!).render(<Shell />);
