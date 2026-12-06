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
  davList: (c, rel) => ipcRenderer.invoke('dav-list', c, rel),
  davMkdir: (c, rel) => ipcRenderer.invoke('dav-mkdir', c, rel),
  davDelete: (c, rel) => ipcRenderer.invoke('dav-delete', c, rel),
  davMove: (c, rel, dest) => ipcRenderer.invoke('dav-move', c, rel, dest),
  davDownload: (c, items, dir) => ipcRenderer.invoke('dav-download', c, items, dir),
  davUpload: (c, dir, files) => ipcRenderer.invoke('dav-upload', c, dir, files),
  onDavProgress: (cb) => { const f = (_e, p) => cb(p); ipcRenderer.on('dav-progress', f); return () => ipcRenderer.removeListener('dav-progress', f); },
  smbConnect: (share, user, pass) => ipcRenderer.invoke('smb-connect', share, user, pass),
  smbList: () => ipcRenderer.invoke('smb-list'),
  smbDisconnect: (d) => ipcRenderer.invoke('smb-disconnect', d),
  sysStatic: () => ipcRenderer.invoke('sys-static'),
  sysLive: () => ipcRenderer.invoke('sys-live'),
  sysPerfStart: () => ipcRenderer.invoke('sys-perf-start'),
  onSysPerf: (cb) => { const f = (_e, v) => cb(v); ipcRenderer.on('sys-perf', f); return () => ipcRenderer.removeListener('sys-perf', f); },
  onSysGpu: (cb) => { const f = (_e, v) => cb(v); ipcRenderer.on('sys-gpu', f); return () => ipcRenderer.removeListener('sys-gpu', f); },
  sysAdmin: () => ipcRenderer.invoke('sys-admin'),
  sysAdminData: () => ipcRenderer.invoke('sys-admin-data'),
  relaunchAdmin: (open) => ipcRenderer.invoke('relaunch-admin', open),
  sysProcs: () => ipcRenderer.invoke('sys-procs'),
  scanAvailable: () => ipcRenderer.invoke('scan-available'),
  scanRun: (job) => ipcRenderer.invoke('scan-run', job),
  scanCancel: () => ipcRenderer.invoke('scan-cancel'),
  onScanProgress: (cb) => { const f = (_e, p) => cb(p); ipcRenderer.on('scan-progress', f); return () => ipcRenderer.removeListener('scan-progress', f); },
  slicers: () => ipcRenderer.invoke('slicers'),
  openInSlicer: (slicer, name, data) => ipcRenderer.invoke('open-in-slicer', slicer, name, data),
  makeFolders: (base, root, paths) => ipcRenderer.invoke('make-folders', base, root, paths),
  htmlToPdf: (html) => ipcRenderer.invoke('html-to-pdf', html),
});
