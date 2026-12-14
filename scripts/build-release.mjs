#!/usr/bin/env node

/* Construye `sentinela` para Linux y Windows en el taller y comprueba que los dos artefactos
 * existen EN EL TALLER (el target vive en `/var/tmp/glory-target/<proyecto>_<rama>`, no en el
 * portátil). Todo pasa por `run-cargo.mjs`, que delega en `rcargo.mjs`.
 *
 * [por que la comprobación es remota] Antes se miraba `../target/x86_64-pc-windows-msvc/...` del
 * portátil: ese directorio no existe nunca (el portátil no compila) y el script decía «falta el
 * .exe» tras un build correcto. El host y la base del target salen de `~/.config/sentinela/config.toml`.
 */

import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const aqui = path.dirname(fileURLToPath(import.meta.url));
const wrapper = path.join(aqui, 'run-cargo.mjs');
const TARGET_WINDOWS = 'x86_64-pc-windows-msvc';

function correr(args) {
  const r = spawnSync(process.execPath, [wrapper, ...args], { stdio: 'inherit', cwd: path.resolve(aqui, '..') });
  if (r.status !== 0) process.exit(r.status ?? 1);
}

/** Valor de una clave de la sección `[taller]` de `config.toml` (o el de por defecto). */
function ajusteTaller(clave, porDefecto) {
  const ruta = path.join(os.homedir(), '.config', 'sentinela', 'config.toml');
  let texto = '';
  try { texto = fs.readFileSync(ruta, 'utf8'); } catch { return porDefecto; }
  const seccion = texto.split(/^\[/m).find((s) => s.startsWith('taller]'));
  if (!seccion) return porDefecto;
  const m = seccion.match(new RegExp(`^${clave}\s*=\s*"([^"]*)"`, 'm'));
  return m ? m[1] : porDefecto;
}

/** Slug de rama como `rcargo.mjs`/`rutas.rs`: minúsculas, `[a-z0-9-]`, nunca vacío. */
function slugRama(rama) {
  const limpio = rama.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-+|-+$/g, '');
  return limpio || 'main';
}

function ramaActual() {
  const r = spawnSync('git', ['rev-parse', '--abbrev-ref', 'HEAD'], { cwd: path.resolve(aqui, '..'), encoding: 'utf8' });
  return (r.stdout || '').trim() || 'main';
}

/** `true` si la ruta existe en el taller (un solo ssh, sin salida). */
function existeRemoto(host, ruta) {
  const r = spawnSync('ssh', ['-o', 'BatchMode=yes', host, `test -f ${JSON.stringify(ruta)}`], { stdio: 'ignore' });
  return r.status === 0;
}

correr(['build', '--release', '-p', 'sentinela-cli']);
// [por que el target explícito] Sin `--target`, `xwin build` compila para Linux y no deja `.exe`:
// el script decía «listo» con el artefacto de Windows ausente (defecto de la etapa `S0`).
correr(['xwin', 'build', '--release', '--target', TARGET_WINDOWS, '-p', 'sentinela-cli']);

const host = ajusteTaller('host', 'dev66');
const base = ajusteTaller('target_base', '/var/tmp/glory-target').replace(/\/+$/, '');
const target = `${base}/sentinela_${slugRama(ramaActual())}`;
const linux = `${target}/release/sentinela`;
const exe = `${target}/${TARGET_WINDOWS}/release/sentinela.exe`;
const faltan = [linux, exe].filter((r) => !existeRemoto(host, r));
if (faltan.length) {
  console.error(`faltan artefactos en ${host}: ${faltan.join(', ')}`);
  console.error('el contenedor xwin necesita `lld` y el target MSVC; revisa `sentinela doctor`.');
  process.exit(1);
}
console.log(`listo: ${linux} y ${exe} (en ${host})`);
