import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import '@openui/dist/openui.css';
import './styles.css';
import { App } from './App';
import { OverlayApp } from './overlay';

function isOverlay(): boolean {
  const w = window as unknown as { __TAURI_INTERNALS__?: { metadata?: { currentWindow?: { label?: string } } } };
  if (w.__TAURI_INTERNALS__?.metadata?.currentWindow?.label === 'overlay') return true;
  return new URLSearchParams(location.search).has('overlay');
}

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    {isOverlay() ? <OverlayApp /> : <App />}
  </StrictMode>,
);
