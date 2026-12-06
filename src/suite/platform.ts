// Unterschied Browser / Desktop-App an einer Stelle. Die Desktop-App (Electron) stellt window.opensuite bereit.
export interface FfmpegJob { inputPath?: string; inputData?: Uint8Array; inputExt: string; args: string[]; outExt: string; jobId: string }
export interface GpuInfo { name: string; temp: number | null; load: number | null; power: number | null; powerLimit: number | null; memUsed: number | null; memTotal: number | null; clock: number | null; fan: number | null }
export interface DavConn { url: string; user: string; pass: string; insecure: boolean }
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
