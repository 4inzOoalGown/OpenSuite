// Nur für den Selbsttest: rendert Fotos rund um ein strukturiertes Objekt (wie ein echter Rundum-Scan).
import * as THREE from 'three';

function noiseTexture(seed: number) {
  const c = document.createElement('canvas'); c.width = c.height = 1024;
  const g = c.getContext('2d')!;
  let s = seed; const rnd = () => ((s = (s * 16807) % 2147483647) / 2147483647);
  g.fillStyle = '#888'; g.fillRect(0, 0, 1024, 1024);
  for (let i = 0; i < 2500; i++) { g.fillStyle = `hsl(${rnd() * 360},${40 + rnd() * 50}%,${20 + rnd() * 60}%)`; g.beginPath(); g.arc(rnd() * 1024, rnd() * 1024, 4 + rnd() * 28, 0, 7); g.fill(); }
  const t = new THREE.CanvasTexture(c); t.colorSpace = THREE.SRGBColorSpace; return t;
}

export async function renderTestPhotos(n = 36, w = 800, h = 600): Promise<{ name: string; data: Uint8Array }[]> {
  const renderer = new THREE.WebGLRenderer({ antialias: true, preserveDrawingBuffer: true });
  renderer.setSize(w, h);
  const scene = new THREE.Scene(); scene.background = new THREE.Color(0xd8dde3);
  scene.add(new THREE.HemisphereLight(0xffffff, 0x666666, 2.2));
  const box = new THREE.Mesh(new THREE.BoxGeometry(1, 1, 1), new THREE.MeshStandardMaterial({ map: noiseTexture(7) })); box.position.y = 0.5; scene.add(box);
  const cyl = new THREE.Mesh(new THREE.CylinderGeometry(0.3, 0.3, 1.4, 48), new THREE.MeshStandardMaterial({ map: noiseTexture(11) })); cyl.position.set(0.9, 0.7, -0.3); scene.add(cyl);
  const ground = new THREE.Mesh(new THREE.PlaneGeometry(5, 5), new THREE.MeshStandardMaterial({ map: noiseTexture(3) })); ground.rotation.x = -Math.PI / 2; scene.add(ground);
  const cam = new THREE.PerspectiveCamera(50, w / h, 0.1, 50);
  const out: { name: string; data: Uint8Array }[] = [];
  for (let i = 0; i < n; i++) {
    const ring = i < n / 2 ? 0 : 1, a = ((i % (n / 2)) / (n / 2)) * Math.PI * 2 + ring * 0.1;
    cam.position.set(Math.cos(a) * 3.2, ring ? 2.4 : 1.2, Math.sin(a) * 3.2); cam.lookAt(0.3, 0.5, 0);
    renderer.render(scene, cam);
    const b = await new Promise<Blob>((r) => renderer.domElement.toBlob((x) => r(x!), 'image/jpeg', 0.92));
    out.push({ name: `foto_${String(i).padStart(2, '0')}.jpg`, data: new Uint8Array(await b.arrayBuffer()) });
  }
  renderer.dispose();
  return out;
}
