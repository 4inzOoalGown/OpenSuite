import { writeFileSync } from 'node:fs';

const [marker, ms = '1200'] = process.argv.slice(2);
writeFileSync(marker, JSON.stringify({ started: Date.now(), argv: process.argv.slice(2), cwd: process.cwd() }));
setTimeout(() => process.exit(0), Number(ms));
