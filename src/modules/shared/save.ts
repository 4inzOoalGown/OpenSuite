// Speichern für alle Programme: Desktop in den Zielordner (oder fragen), Browser als Download.
import { desktop, download, isDesktop } from '../../suite/platform';
import { getSettings } from '../../suite/settings';

export async function saveBlob(blob: Blob, name: string): Promise<string> {
  if (isDesktop) {
    const s = getSettings();
    const dir = s.outDir || (await desktop!.chooseFolder());
    if (!dir) return 'Abgebrochen';
    const [p] = await desktop!.saveFiles(dir, [{ name, data: new Uint8Array(await blob.arrayBuffer()) }]);
    return `Gespeichert: ${p}`;
  }
  download(blob, name);
  return `${name} heruntergeladen`;
}
