#!/usr/bin/env node

/* Construye `sentinela` para Linux y Windows en el taller.
 *
 * [por que] El `.exe` se genera con `cargo xwin` y solo desdel taller (AGENTS §1): el portátil no
 * compila. Todo pasa por `run-cargo.mjs`, que a su vez delega en `rcargo.mjs`.
 */

import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const aqui = path.dirname(fileURLToPath(import.meta.url));
const wrapper = path.join(aqui, 'run-cargo.mjs');

function correr(args) {
  const r = spawnSync(process.execPath, [wrapper, ...args], { stdio: 'inherit', cwd: path.resolve(aqui, '..') });
  if (r.status !== 0) process.exit(r.status ?? 1);
}

const TARGET_WINDOWS = 'x86_64-pc-windows-msvc';

correr(['build', '--release', '-p', 'sentinela-cli']);
// [por que el target explícito] Sin `--target`, `xwin build` compila para Linux y no deja `.exe`:
// el script decía «listo» con el artefacto de Windows ausente (defecto de la etapa `S0`).
correr(['xwin', 'build', '--release', '--target', TARGET_WINDOWS, '-p', 'sentinela-cli']);

const exe = path.resolve(aqui, '..', 'target', TARGET_WINDOWS, 'release', 'sentinela.exe');
if (!fs.existsSync(exe)) {
  console.error(`falta el .exe: ${exe}`);
  console.error('el contenedor xwin necesita `lld` y el target MSVC; revisa `sentinela doctor`.');
  process.exit(1);
}
console.log(`listo: target/release/sentinela y ${exe}`);
