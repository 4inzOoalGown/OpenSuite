import { spawn } from 'node:child_process';

const BIN = process.env.OPENMONITOR_BIN;
let child = null;
let samples = [];
let interval = 1000;

function start() {
  stopAll();
  samples = [];
  const c = spawn(BIN, ['--json', '--interval-ms', String(interval)], { stdio: ['ignore', 'pipe', 'ignore'] });
  let buf = '';
  c.stdout.on('data', (d) => {
    buf += d;
    let i;
    while ((i = buf.indexOf('\n')) >= 0) {
      const line = buf.slice(0, i);
      buf = buf.slice(i + 1);
      if (line.trim()) { samples.push(JSON.parse(line)); if (samples.length > 3600) samples.shift(); }
    }
  });
  child = c;
}

export function stopAll() {
  if (child) { child.kill(); child = null; }
}

export async function handle(cmd, args) {
  switch (cmd) {
    case 'start': interval = args.interval_ms ?? interval; start(); return { interval_ms: interval };
    case 'stop': stopAll(); return null;
    case 'samples': return samples.filter((s) => s.at_ms > (args.since ?? -1));
    case 'save_csv': throw new Error('Only available in the desktop app');
    default: throw new Error(`unknown command ${cmd}`);
  }
}
