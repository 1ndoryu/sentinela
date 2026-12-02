#!/usr/bin/env node

/* Construye `sentinela` para Linux y Windows en la 89.
 *
 * [por que] El `.exe` se genera con `cargo xwin` y solo desde la 89 (AGENTS §1): el portátil no
 * compila. Todo pasa por `run-cargo.mjs`, que a su vez delega en `rcargo.mjs`.
 */

import { spawnSync } from 'node:child_process';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const aqui = path.dirname(fileURLToPath(import.meta.url));
const wrapper = path.join(aqui, 'run-cargo.mjs');

function correr(args) {
  const r = spawnSync(process.execPath, [wrapper, ...args], { stdio: 'inherit', cwd: path.resolve(aqui, '..') });
  if (r.status !== 0) process.exit(r.status ?? 1);
}

correr(['build', '--release', '-p', 'sentinela-cli']);
correr(['xwin', 'build', '--release', '-p', 'sentinela-cli']);
console.log('listo: target/release/sentinela y target/x86_64-pc-windows-msvc/release/sentinela.exe');
