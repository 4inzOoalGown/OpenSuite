// Einstieg: richtige Umwandlung zu Eingabe + Zielformat wählen.
import { categoryOf } from './formats';
import { type Ctx, type Opts, type Out, UserError, extOf } from './types';

export async function convert(file: File, to: string, o: Opts, ctx: Ctx): Promise<Out[]> {
  const ext = extOf(file.name);
  const cat = categoryOf(ext);
  if (!cat) throw new UserError(`Das Format .${ext || '?'} wird (noch) nicht unterstützt.`);
  if (cat === 'media' || (ext === 'gif' && (to === 'mp4' || to === 'webm'))) return (await import('./media')).convertMedia(file, to, o, ctx);
  if (cat === 'cad' || (ext === 'pdf' && (to === 'dxf' || to === 'dwg' || to === 'svg')) || (cat === 'bild' && (to === 'svg' || to === 'dxf' || to === 'dwg'))) {
    if (ext === 'svg' && to !== 'dxf' && to !== 'dwg') return (await import('./image')).convertImage(file, to, o);
    return (await import('./cad')).convertCad(file, to, o, ctx);
  }
  if (cat === 'bild') return (await import('./image')).convertImage(file, to, o);
  if (cat === 'dok') return (await import('./docs')).convertDoc(file, to, o, ctx);
  if (cat === 'daten') return (await import('./data')).convertData(file, to, o);
  if (cat === 'd3') return (await import('./model3d')).convertModel(file, to, o, ctx);
  throw new UserError('Nicht unterstützt.');
}

/** Mehrere PDFs/Bilder zu einer PDF */
export async function mergePdf(files: File[], o: Opts, name: string): Promise<Out> {
  return (await import('./docs')).mergeToPdf(files, o, name);
}
