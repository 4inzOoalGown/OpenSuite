const { contextBridge, ipcRenderer, webUtils } = require('electron');

contextBridge.exposeInMainWorld('opensuite', {
  version: process.versions.electron ? `Electron ${process.versions.electron}` : 'Desktop',
  // Launcher
  programs: () => ipcRenderer.invoke('programs'),
  launch: (id) => ipcRenderer.invoke('launch', id),
  showLauncher: () => ipcRenderer.invoke('show-launcher'),
  info: () => ipcRenderer.invoke('suite-info'),
  onProgramsChanged: (cb) => {
    const f = (_e, list) => cb(list);
    ipcRenderer.on('programs-changed', f);
    return () => ipcRenderer.removeListener('programs-changed', f);
  },
  // Dateien und Umwandlung
  pathForFile: (file) => { try { return webUtils.getPathForFile(file) || ''; } catch { return ''; } },
  ffmpeg: (job) => ipcRenderer.invoke('ffmpeg', job),
  cancelFfmpeg: (id) => ipcRenderer.invoke('ffmpeg-cancel', id),
  onFfmpegProgress: (cb) => {
    const f = (_e, id, p) => cb(id, p);
    ipcRenderer.on('ffmpeg-progress', f);
    return () => ipcRenderer.removeListener('ffmpeg-progress', f);
  },
  chooseFolder: () => ipcRenderer.invoke('choose-folder'),
  saveFiles: (dir, files) => ipcRenderer.invoke('save-files', dir, files),
  openPath: (p) => ipcRenderer.invoke('open-path', p),
  makeFolders: (base, root, paths) => ipcRenderer.invoke('make-folders', base, root, paths),
  htmlToPdf: (html) => ipcRenderer.invoke('html-to-pdf', html),
});
