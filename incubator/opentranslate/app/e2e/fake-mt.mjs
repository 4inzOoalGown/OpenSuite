import { createInterface } from 'node:readline';

const [src, tgt] = process.argv.slice(2);
const out = [];
const rl = createInterface({ input: process.stdin });
rl.on('line', (l) => out.push(`CMD[${src}>${tgt}:${l}]`));
rl.on('close', () => process.stdout.write(out.join('\n') + '\n'));
