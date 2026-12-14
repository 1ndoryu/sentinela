#!/usr/bin/env node

/* Compila y prueba `sentinela` en la VPS principal (taller remoto).
 *
 * [por que delega] `rcargo.mjs` es el único camino a cargo del área: pone la sesión de Mutagen,
 * el `cm-heavy`, el target del taller y la BD por rama. Un `ssh … cargo` propio perdería las tres
 * cosas (AGENTS §2: ninguna vía paralela a un wrapper). */

import { spawnSync } from 'node:child_process';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const aqui = path.dirname(fileURLToPath(import.meta.url));
const rcargo = path.resolve(aqui, '..', '..', 'workspace-manager', 'scripts', 'remoto', 'rcargo.mjs');
const r = spawnSync(process.execPath, [rcargo, ...process.argv.slice(2)], { stdio: 'inherit', cwd: process.cwd() });
process.exit(r.status ?? 1);
