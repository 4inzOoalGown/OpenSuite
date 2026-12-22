import type { ReactNode } from 'react';
import { Icon } from './ui';

const own: Record<string, ReactNode> = {
  lock: <><rect x="3" y="7" width="10" height="7.5" /><path d="M5.5 7V5a2.5 2.5 0 0 1 5 0v2" /></>,
  eye: <><path d="M1.5 8s2.5-4.5 6.5-4.5S14.5 8 14.5 8 12 12.5 8 12.5 1.5 8 1.5 8z" /><circle cx="8" cy="8" r="2" /></>,
  eyeoff: <><path d="M1.5 8s2.5-4.5 6.5-4.5S14.5 8 14.5 8 12 12.5 8 12.5 1.5 8 1.5 8z" /><path d="m2.5 13.5 11-11" /></>,
  key: <><circle cx="5" cy="8" r="2.5" /><path d="M7.5 8h7M12 8v2.5M14 8v2" /></>,
  dice: <><rect x="2" y="2" width="12" height="12" /><circle cx="5.5" cy="5.5" r=".6" /><circle cx="10.5" cy="10.5" r=".6" /><circle cx="8" cy="8" r=".6" /></>,
  note: <><path d="M3.5 1.5h9v13h-9z" /><path d="M5.5 5h5M5.5 8h5M5.5 11h3" /></>,
  user: <><circle cx="8" cy="5.5" r="2.5" /><path d="M3 14c.5-3 2.5-4.5 5-4.5s4.5 1.5 5 4.5" /></>,
  tag: <><path d="M1.5 8.5v-7h7l6 6-7 7z" /><circle cx="5" cy="5" r="1" /></>,
};

export function Ic({ name }: { name: string }) {
  if (name in own) return <svg className="ou-icon" viewBox="0 0 16 16" aria-hidden="true">{own[name]}</svg>;
  return <Icon name={name} />;
}
