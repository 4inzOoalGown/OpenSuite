// 3D-Modelle: STL, OBJ, PLY, GLB/GLTF, 3MF lesen → STL, OBJ, PLY, GLB schreiben (mit three.js).
import { type Ctx, type Opts, type Out, UserError, base, blob, extOf } from './types';

export async function convertModel(file: File, to: string, _o: Opts, ctx: Ctx): Promise<Out[]> {
  const THREE = await import('three');
  const ext = extOf(file.name);
  let scene: InstanceType<typeof THREE.Object3D>;
  const mat = new THREE.MeshStandardMaterial({ color: 0xcccccc });
  try {
    switch (ext) {
      case 'stl': { const { STLLoader } = await import('three/examples/jsm/loaders/STLLoader.js'); scene = new THREE.Mesh(new STLLoader().parse(await file.arrayBuffer()), mat); break; }
      case 'ply': { const { PLYLoader } = await import('three/examples/jsm/loaders/PLYLoader.js'); const g = new PLYLoader().parse(await file.arrayBuffer()); scene = g.index || g.attributes.position.count % 3 === 0 ? new THREE.Mesh(g, mat) : new THREE.Points(g); break; }
      case 'obj': { const { OBJLoader } = await import('three/examples/jsm/loaders/OBJLoader.js'); scene = new OBJLoader().parse(await file.text()); break; }
      case 'glb': case 'gltf': {
        const { GLTFLoader } = await import('three/examples/jsm/loaders/GLTFLoader.js');
        const data = ext === 'glb' ? await file.arrayBuffer() : await file.text();
        const g = await new GLTFLoader().parseAsync(data as any, '');
        scene = g.scene; break;
      }
      case '3mf': { const { ThreeMFLoader } = await import('three/examples/jsm/loaders/3MFLoader.js'); scene = new ThreeMFLoader().parse(await file.arrayBuffer()); break; }
      default: throw new UserError(`${ext.toUpperCase()} wird nicht unterstützt.`);
    }
  } catch (e: any) {
    if (e instanceof UserError) throw e;
    const msg = String(e?.message || e);
    throw new UserError(ext === 'gltf' && /fetch|load|uri/i.test(msg)
      ? 'Diese GLTF verweist auf externe Dateien (.bin, Texturen). Bitte als GLB oder mit eingebetteten Daten verwenden.'
      : `${ext.toUpperCase()} konnte nicht gelesen werden: ${msg.slice(0, 140)}`);
  }
  scene.updateMatrixWorld(true);
  ctx.progress(0.5);
  let meshes = 0;
  scene.traverse((o: any) => { if (o.isMesh || o.isPoints) meshes++; });
  if (!meshes) throw new UserError('Das Modell enthält keine Geometrie.');
  const b = base(file.name);
  switch (to) {
    case 'stl': {
      const { STLExporter } = await import('three/examples/jsm/exporters/STLExporter.js');
      const dv = new STLExporter().parse(scene, { binary: true }) as DataView;
      return [{ name: `${b}.stl`, blob: blob(dv.buffer as ArrayBuffer, 'model/stl') }];
    }
    case 'obj': {
      const { OBJExporter } = await import('three/examples/jsm/exporters/OBJExporter.js');
      return [{ name: `${b}.obj`, blob: blob(new OBJExporter().parse(scene), 'model/obj') }];
    }
    case 'ply': {
      const { PLYExporter } = await import('three/examples/jsm/exporters/PLYExporter.js');
      const out = await new Promise<ArrayBuffer | string>((res) => new PLYExporter().parse(scene, (r: any) => res(r), { binary: true }));
      return [{ name: `${b}.ply`, blob: blob(out as ArrayBuffer, 'application/octet-stream') }];
    }
    case 'glb': {
      const { GLTFExporter } = await import('three/examples/jsm/exporters/GLTFExporter.js');
      const out = await new GLTFExporter().parseAsync(scene, { binary: true });
      return [{ name: `${b}.glb`, blob: blob(out as ArrayBuffer, 'model/gltf-binary') }];
    }
  }
  throw new UserError(`Nach ${to.toUpperCase()} wird nicht unterstützt.`);
}
