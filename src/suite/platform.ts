// Unterschied Browser / Desktop-App an einer Stelle. Die Desktop-App (Electron) stellt window.opensuite bereit.
export interface FfmpegJob { inputPath?: string; inputData?: Uint8Array; inputExt: string; args: string[]; outExt: string; jobId: string }
export interface ProgramState { id: string; title: string; version: string | null; running: boolean }
export interface DesktopApi {
  version: string;
  programs(): Promise<ProgramState[]>;
  launch(id: string): Promise<{ id: string; already: boolean }>;
  showLauncher(): Promise<void>;
  info(): Promise<{ portable: string | null; dataDir: string; electron: string; stickDir: string | null }>;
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
