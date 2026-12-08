// Unterschied Browser / Desktop-App an einer Stelle. Die Desktop-App (Electron) stellt window.opensuite bereit.
export interface FfmpegJob { inputPath?: string; inputData?: Uint8Array; inputExt: string; args: string[]; outExt: string; jobId: string }
export interface GpuInfo { name: string; temp: number | null; load: number | null; power: number | null; powerLimit: number | null; memUsed: number | null; memTotal: number | null; clock: number | null; fan: number | null }
export interface DavConn { url: string; user: string; pass: string; insecure: boolean }
export interface UpdateInfo { current: string; newer: boolean; reason?: string; version?: string; notes?: string; page?: string; asset?: { name: string; size: number; url: string } | null; canInstall?: boolean }
export interface ProgramState { id: string; title: string; version: string | null; running: boolean }
export interface DesktopApi {
  version: string;
  programs(): Promise<ProgramState[]>;
  launch(id: string): Promise<{ id: string; already: boolean }>;
  showLauncher(): Promise<void>;
  info(): Promise<{ portable: string | null; dataDir: string; electron: string; stickDir: string | null }>;
  davList(c: DavConn, rel: string): Promise<string>;
  davMkdir(c: DavConn, rel: string): Promise<boolean>;
  davDelete(c: DavConn, rel: string): Promise<boolean>;
  davMove(c: DavConn, rel: string, dest: string): Promise<boolean>;
  davDownload(c: DavConn, items: { path: string; name: string }[], dir?: string): Promise<string[] | null>;
  davUpload(c: DavConn, dir: string, files: { name: string; path?: string; data?: Uint8Array }[]): Promise<boolean>;
  onDavProgress(cb: (p: { i: number; n: number; name: string; p: number }) => void): () => void;
  smbConnect(share: string, user: string, pass: string): Promise<string | null>;
  smbList(): Promise<{ status: string; drive: string; share: string }[]>;
  smbDisconnect(drive: string): Promise<boolean>;
  sysStatic(): Promise<any>;
  sysLive(): Promise<{ cpu: number; per: number[]; memTotal: number; memFree: number; uptime: number; speed: number }>;
  sysPerfStart(): Promise<boolean>;
  onSysPerf(cb: (v: any) => void): () => void;
  onSysGpu(cb: (v: GpuInfo[]) => void): () => void;
  backupInfo(): Promise<{ scansMB: number; libKB: number }>;
  backupCreate(localStorageJson: string, opts?: { scans?: boolean; dir?: string }): Promise<string>;
  backupRestore(zip: string): Promise<string>;
  backupTempDir(): Promise<string>;
  chooseFile(filters?: { name: string; extensions: string[] }[]): Promise<string | null>;
  relaunch(): Promise<void>;
  updateCheck(): Promise<UpdateInfo>;
  updateInstall(): Promise<boolean>;
  updateCancel(): Promise<void>;
  onUpdateProgress(cb: (p: { stage: string; pct: number }) => void): () => void;
  llmInfo(): Promise<{ ok: boolean; have: boolean; file: string; mb: number; label: string }>;
  llmDownload(): Promise<boolean>;
  llmSummarize(text: string, opts?: { context?: string }): Promise<{ text: string; seconds: number; device: string; parts: number }>;
  llmCancel(): Promise<void>;
  dwgAvailable?(): Promise<boolean>;
  knxSearch(): Promise<{ ip: string; port: number; name: string; pa: string; via: string }[]>;
  knxConnect(o: { ip: string; port?: number }): Promise<{ connected: boolean; ip: string; pa: string; error: string }>;
  knxDisconnect(): Promise<boolean>;
  knxSend(o: { dst: string; kind: 'write' | 'read' | 'response'; data: number | number[] }): Promise<boolean>;
  knxState(): Promise<{ connected: boolean; ip: string; pa: string; error: string }>;
  onKnxTelegram(cb: (t: unknown) => void): () => void;
  onKnxState(cb: (s: { connected: boolean; ip: string; pa: string; error: string }) => void): () => void;
  dxfToDwg?(dxf: string, version?: string): Promise<Uint8Array>;
  recover?(op: string, args?: unknown): Promise<any>;
  onRecoverProgress?(cb: (p: { job: string; phase: string; done: number; total: number; file?: string; bad?: number }) => void): () => void;
  onLlmProgress(cb: (p: { stage: string; pct: number; partial?: string }) => void): () => void;
  speechModels(): Promise<{ ok: boolean; models: { file: string; label: string; mb: number; have: boolean }[] }>;
  speechDownload(file: string): Promise<boolean>;
  speechRun(job: { model: string; lang: string; prompt?: string; path?: string; data?: Uint8Array; ext?: string }): Promise<{ text: string; srt: string; seconds: number; model: string }>;
  speechCancel(): Promise<void>;
  onSpeechProgress(cb: (p: { stage: string; pct: number }) => void): () => void;
  netInfo(): Promise<{ hostname: string; adapters: { name: string; ip: string; mask: string; mac: string; cidr: string; gateway?: string; dns?: string }[] }>;
  netScan(ip: string, mask: string, opts?: { ports?: boolean }): Promise<{ ip: string; ms: number | null; ttl: number | null; arpOnly?: boolean; mac: string; vendor: string; name: string; self: boolean; ports: { port: number; label: string }[] }[]>;
  onNetProgress(cb: (v: { done: number; total: number; found?: string }) => void): () => void;
  netPing(host: string): Promise<{ ok: boolean; ms: number | null; ttl: number | null }>;
  netPorts(host: string, list: string): Promise<{ port: number; open: boolean; label: string }[]>;
  netWol(mac: string, broadcast?: string): Promise<boolean>;
  netTrace(host: string): Promise<{ n: number; ip: string; times: string[] }[]>;
  onNetTraceHop(cb: (h: { n: number; ip: string; times: string[] }) => void): () => void;
  netDns(name: string): Promise<string[]>;
  photosList(dir: string): Promise<{ name: string; size: number; mtime: string; taken: string | null }[]>;
  photosRead(dir: string, name: string): Promise<Uint8Array>;
  photosWrite(dir: string, name: string, data: Uint8Array): Promise<string>;
  photosRename(dir: string, pairs: { from: string; to: string }[]): Promise<number>;
  photosUndoInfo(dir: string): Promise<{ date: string; pairs: { from: string; to: string }[] } | null>;
  photosUndo(dir: string): Promise<number>;
  usbInfo(): Promise<{ drive: string; rel: string; packaged: boolean; removable: boolean; serial: string; name: string; autostart: boolean; watcher: boolean; autorun: boolean }>;
  usbSetup(): Promise<boolean>;
  usbAutostart(on: boolean): Promise<boolean>;
  sysAdmin(): Promise<boolean>;
  sysAdminData(): Promise<any>;
  relaunchAdmin(open?: string): Promise<boolean>;
  sysProcs(): Promise<{ name: string; count: number; cpu: number; mem: number; title: string }[]>;
  scanAvailable(): Promise<{ cpu: boolean; cuda: boolean; mvs: boolean; nvidia: boolean }>;
  scanRun(job: { name: string; quality: 'schnell' | 'normal' | 'genau'; order: 'frei' | 'reihenfolge'; mode: 'punkte' | 'netz'; gpu?: boolean; timing?: boolean; files: { name: string; path?: string; data?: Uint8Array }[] }): Promise<{ dir: string; registered: number; total: number; models: number; method: string; notes: string[]; cloud: Uint8Array | null; mesh: Uint8Array | null }>;
  scanCancel(): Promise<void>;
  onScanProgress(cb: (p: { stage: string; pct: number; line: string }) => void): () => void;
  slicers(): Promise<string[]>;
  openInSlicer(slicer: string, name: string, data: Uint8Array): Promise<string>;
  makeFolders(base: string, root: string, paths: string[]): Promise<{ root: string; created: number; existed: number }>;
  onProgramsChanged(cb: (list: ProgramState[]) => void): () => void;
  pathForFile(file: File): string;
  ffmpeg(job: FfmpegJob): Promise<Uint8Array>;
  cancelFfmpeg(jobId: string): Promise<void>;
  onFfmpegProgress(cb: (jobId: string, p: number) => void): () => void;
  chooseFolder(): Promise<string | null>;
  saveFiles(dir: string, files: { name: string; data: Uint8Array }[]): Promise<string[]>;
  openPath(p: string): Promise<void>;
  htmlToPdf(html: string): Promise<Uint8Array>;
}
declare global { interface Window { opensuite?: DesktopApi } }

export const desktop: DesktopApi | undefined = typeof window !== 'undefined' ? window.opensuite : undefined;
export const isDesktop = !!desktop;

/** Browser: Datei herunterladen */
export function download(blob: Blob, name: string) {
  const url = URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.href = url; a.download = name; a.style.display = 'none';
  document.body.appendChild(a); a.click(); a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 60_000);
}
