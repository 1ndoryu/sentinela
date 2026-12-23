# Roadmap — sentinela

Gate y mando del taller en un solo binario Rust (`beta 0.1.0`). Hace el corte L→R: `sentinela` es
el gate oficial desde el 2026-12-14; Sentinel, VarSense y `workspace-manager` son legacy sin uso
(§7 del área).

## Contexto

Flujo vigente (2026-12-22): `sentinela cargo` enruta solo el trabajo: `R:` local en RAM (`0,7 s`)
→ 66 caliente (`2–11 s`) → Colab Pro pool `colab-1..2` en config (código hasta 6 sesiones
`taller-cpu`..`taller-cpu-6`, SG-47; `8 vCPU` / `50 GiB` c/u, prioridades `0-1`, por delante de
`freestyle-1` e `instabox-1`) → cola 66 con `exit 76`; `--release`, `--ignored` (con
`--profile release-rapido`), targets fríos y `xwin` local van al pool. `sentinela run --colab`,
`sentinela colab up|status|stop|limpiar`, `sentinela ruta [--vivo]`, `sentinela cola` y
`sentinela uso --motores` dan mando y telemetría. Sellos oficiales (`check`, `test`, `close`),
suites completas, BD PostgreSQL y `cm-heavy` siguen solo en la 66; la 89 está fuera de servicio.
Deploys Rust: `coolify-manager deploy-service --image` (Sengi + GHCR, pull `5 s` en la 66).

Planes archivados Pistas 1–5 (`SG-22`, `SG-23`, `SG-24`, `CM-BUILD-EFIMERO`); evidencia en
`Agente/completados/tareas-2026-12-21.md` y `Agente/completados/tareas-2026-12-22.md`. Estado del
gate (2026-12-23): `sentinela check` `0` hallazgos; binarios nuevos instalados en 66 (`self-install`)
y portátil (`build-exe.yml` run `51347741812`, sha256 `sha256 del artefacto verificado`);
guard en `bloqueo`, hooks globales y `PreToolUse` activos. En OpenCode V2 el plugin local
`sentinela.guardia` (`~/.config/opencode/plugins/sentinela-guardia.js`, hooks `execute.before` y
`shell.create.before` → `sentinela guardia hook-claude`) bloquea `shell` directo, `tools.shell`
dentro de `execute` y el shell directo de la API/UI (`POST /api/session/{id}/shell`); se versiona
en `scripts/guardia-opencode.js` y se instala con `sentinela guardia instalar-opencode`.
Tareas de guard, cuota, `sentinela run`, RAM y skill cerradas; `doctor` añade `ram_disco` (avisó `FALLA` al medir 0.94 GB < umbral
de 1.0 GB; al cierre `OK`, 13 comprobaciones y 0 fallos). Beta: todo error o falso positivo en uso real se corrige aquí en la misma tarea.
Al cierre del 2026-12-23: `SG-63`..`SG-73` completadas y archivadas (evidencia en `Agente/completados/tareas-2026-12-23.md`); `doctor` con 16 comprobaciones y 0 fallos.

## Siguiente bloque

- `SG-74` — bajar el `up` ya-arriba a <10 s (medido 11–13 s el 2026-12-23).

## Pendientes

- [ ] `SG-74` — **Bajar `sentinela up --sin-bd` ya-arriba de 11–13 s a <10 s (resto del DoD de `SG-63`).** Medido 2026-12-23 en WANDORI-OS: 30 s con trabajo por delante y 11 s ya-arriba (`motores.log`: `up ok 11`) con el front saltado por huella; el resto es arranque en frío del binario y los SSH de situación/sonda. Hecho cuando: dos mediciones seguidas <10 s en `WANDORI-OS` sin perder la sonda de estado que evita arranques duplicados.
- [ ] `SG-75` — **Cerrar la Fase 6 de `SG-65`: mediciones en 4 proyectos y envs/cron en la 66.** Medir `up --sin-bd` sin cambios (objetivo <10 s; WANDORI-OS ya midió 11–13 s el 2026-12-23) en `MN-Inmobiliaria`, `PROYECTO TASKS` y `separador-vst`; instalar el cron nocturno (`sentinela precalentar --instalar-cron`) y verificar `CM_HEAVY_MIN_MB` (3072) y el barrido 80/60 en la 66. Plan: `Agente/planes/plan-flota-caliente-sin-esperas-2026-12-23.md` (Fase 6).
















## Bloqueos

- La VPS 89 está fuera de servicio desde el 2026-12-14; el taller vive en la principal (66).
  No se reabre sin decisión de la usuaria.
- El respaldo de datos de la 89 no se puede hacer (fuera de servicio).

## Planes activos
- `Agente/planes/plan-flota-caliente-sin-esperas-2026-12-23.md` — `SG-75` — Fase 6 de la flota caliente: mediciones en 4 proyectos, cron nocturno y envs de la 66 (SG-65 Fases 1–5 ya hechas).


