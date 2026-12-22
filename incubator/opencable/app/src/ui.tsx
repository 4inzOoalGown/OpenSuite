import { Icon as Base } from '@openui/react';

export * from '@openui/react';

const extra: Record<string, React.ReactNode> = {
  cursor: <path d="M4 2.5v10l2.8-2.6 1.9 4.1 1.6-.7-1.9-4.1H12z" />,
  nodeadd: <><rect x="2.5" y="2.5" width="5" height="5" /><path d="M11.5 8.5v5M9 11h5" /></>,
  segadd: <><path d="M3 13 11 5" /><rect x="1.5" y="11.5" width="3" height="3" /><rect x="9.5" y="3.5" width="3" height="3" /></>,
  minus: <path d="M3 8h10" />,
  fit: <><path d="M2.5 6V2.5H6M10 2.5h3.5V6M13.5 10v3.5H10M6 13.5H2.5V10" /><rect x="5.5" y="5.5" width="5" height="5" /></>,
  save: <><path d="M2.5 2.5h9l2 2v9h-11z" /><path d="M5 2.5v3.5h5V2.5M5 13.5V9.5h6v4" /></>,
  redo: <><path d="M11.5 6.5h-6a3 3 0 0 0 0 6H9" /><path d="M9.5 4 12 6.5 9.5 9" /></>,
  route: <><circle cx="3.5" cy="12.5" r="1.5" /><circle cx="12.5" cy="3.5" r="1.5" /><path d="M5 12.5h4.5v-9H11" /></>,
  layers: <><path d="M8 2 14 5 8 8 2 5z" /><path d="m2 8 6 3 6-3M2 11l6 3 6-3" /></>,
  list: <path d="M5.5 4h8M5.5 8h8M5.5 12h8M2.5 4h.5M2.5 8h.5M2.5 12h.5" />,
  ruler: <><rect x="1.5" y="5" width="13" height="6" /><path d="M4 5v2.5M6.5 5v3.5M9 5v2.5M11.5 5v3.5" /></>,
  cable: <><path d="M2 12c3 0 3-8 6-8s3 8 6 8" /></>,
  drum: <><ellipse cx="8" cy="3.5" rx="5" ry="1.8" /><ellipse cx="8" cy="12.5" rx="5" ry="1.8" /><path d="M5 5v6M11 5v6M5 7h6M5 9h6" /></>,
  tag: <><path d="M2.5 2.5h5l6 6-5 5-6-6z" /><circle cx="5.5" cy="5.5" r="1" /></>,
  plug: <><path d="M5.5 2v3M10.5 2v3M4 5h8v3a4 4 0 0 1-8 0zM8 12v2.5" /></>,
};

export function Icon({ name, className = 'ou-icon' }: { name: string; className?: string }) {
  if (!(name in extra)) return <Base name={name} className={className} />;
  return <svg className={className} viewBox="0 0 16 16" aria-hidden="true">{extra[name]}</svg>;
}
