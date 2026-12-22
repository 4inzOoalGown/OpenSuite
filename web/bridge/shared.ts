export const DATA = '/OpenSuite';
export const IN = '/Datei';
export const OUT = '/Downloads';
export interface FileMsg { name: string; data: Uint8Array }
export type Request = { kind: 'call'; cmd: string; args: unknown } | { kind: 'add'; file: FileMsg } | { kind: 'read'; path: string };
export interface Reply { ok?: unknown; err?: string; files?: FileMsg[] }
