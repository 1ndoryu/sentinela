#!/usr/bin/env node

/* Compila y prueba `sentinela` en el taller remoto (VPS principal).
 *
 * [por que es un shim] `sentinela cargo` ya es el único camino a cargo del área: pone la sesión
 * de Mutagen, el `cm-heavy`, el target del taller y la BD por rama. Este script se conserva solo
 * para no romper la costumbre ni los `package.json` que todavía lo llaman; no tiene lógica propia.
 * Un `ssh … cargo` suelto perdería cola, target y bases (§2 del `AGENTS.md` del área).
 */

import { spawnSync } from 'node:child_process';
import { existsSync } from 'node:fs';
import path from 'node:path';

// El binario instalado: en Windows `sentinela.exe`, en el taller `sentinela`. Se busca en el
// PATH; si no está, se dice y se sale, en vez de compilar en el portátil por accidente.
const nombre = process.platform === 'win32' ? 'sentinela.exe' : 'sentinela';
const directorios = (process.env.PATH || '').split(path.delimiter).filter(Boolean);
const binario = directorios.map((d) => path.join(d, nombre)).find((ruta) => existsSync(ruta));
if (!binario) {
  console.error(`run-cargo: no encuentro ${nombre} en el PATH; instálalo con \`sentinela self-install\``);
  process.exit(1);
}

const r = spawnSync(binario, ['cargo', ...process.argv.slice(2)], { stdio: 'inherit' });
process.exit(r.status ?? 1);
