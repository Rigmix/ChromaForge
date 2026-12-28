import { readFileSync } from 'node:fs';
import assert from 'node:assert/strict';

const [exe] = process.argv.slice(2);
assert.ok(exe, 'Pass the exact built Windows executable path');
const html = readFileSync('desktop/dist/index.html', 'utf8');
const paths = [...html.matchAll(/(?:src|href)="(\/assets\/[A-Za-z0-9._-]+\.(?:js|css))"/g)].map((match) => match[1]);
assert.ok(paths.some((path) => path.endsWith('.js')), 'Missing bundled JS entry');
assert.ok(paths.some((path) => path.endsWith('.css')), 'Missing bundled CSS entry');
const executable = readFileSync(exe);
for (const path of new Set(paths)) {
    assert.ok(executable.includes(Buffer.from(path)), `Embedded asset key missing: ${path}`);
    console.log(`Embedded asset key: ${path}`);
}
