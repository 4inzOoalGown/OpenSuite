import { startServe } from './serve.mjs';

const BIN = process.env.OPENTRANSFER_BIN;
const DATA = process.env.OPENTRANSFER_BRIDGE_DATA;
const desktopOnly = JSON.stringify({ code: 'desktop_only', message: 'Only available in the desktop app', params: {} });
let host;

export function handle(cmd, args) {
  if (cmd === 'pick_files' || cmd === 'pick_folder' || cmd === 'open_link') return Promise.reject(new Error(desktopOnly));
  if (cmd !== 'call') return Promise.reject(new Error(`unknown bridge command ${cmd}`));
  host ??= startServe(BIN, DATA);
  return host.call(String(args.cmd), args.args ?? {});
}

export function stop() {
  return host?.stop();
}
