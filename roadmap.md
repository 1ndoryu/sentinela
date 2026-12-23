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
y portátil (`build-exe.yml` run `51347741812`);
guard en `bloqueo`, hooks globales y `PreToolUse` activos. En OpenCode V2 el plugin local
`sentinela.guardia` (`~/.config/opencode/plugins/sentinela-guardia.js`, hooks `execute.before` y
`shell.create.before` → `sentinela guardia hook-claude`) bloquea `shell` directo, `tools.shell`
dentro de `execute` y el shell directo de la API/UI (`POST /api/session/{id}/shell`); se versiona
en `scripts/guardia-opencode.js` y se instala con `sentinela guardia instalar-opencode`.
Tareas de guard, cuota, `sentinela run`, RAM y skill cerradas; `doctor` añade `ram_disco` (avisó `FALLA` al medir 0.94 GB < umbral
de 1.0 GB; al cierre `OK`, 13 comprobaciones y 0 fallos). Beta: todo error o falso positivo en uso real se corrige aquí en la misma tarea.
Al cierre del 2026-12-23: `SG-63`..`SG-75` completadas y archivadas (evidencia en `Agente/completados/tareas-2026-12-23.md`); `doctor` con 16 comprobaciones y 0 fallos.

## Siguiente bloque

- (ninguno)

## Pendientes

- [ ] `SG-76` — **Corregir falsos `STALL` de `SG-53` en Colab (`PYTHONUNBUFFERED=1`, streaming real en vivo y latido de 0 % CPU en la VM).** Plan en `Agente/planes/plan-colab-stall-y-validador-config-2026-12-23.md`. Evidencia (2026-12-23): `rd-i2-3-09pub.sh` en `replica-sonido` falló 4 veces seguidas por `infra` a los 306–386 s (`overflow.log` `1798045823..1798047018`, `boot=0`, `upload=0`, VM ya caliente) porque `scripts/colab-dev66.sh:26-29` redirige `colab exec` (Python) a `$LOG` sin `PYTHONUNBUFFERED=1` (block buffering 8 KB), silencia el preámbulo en `overflow/colab.rs:255-266` y solo hace `cat "$LOG"` al terminar. Hecho cuando: (1) `colab-dev66.sh` ejecute `colab exec` sin buffering y emita `$LOG` en vivo; (2) `script_colab_shell` imprima etapas de preámbulo y emita latido ligero (`sleep 30` ligado a `kill -0 $CMD_PID`, sin quemar CPU); (3) exista `[overflow] stall_s` y `--stall-s` (sin tocar `~/.profile` de `dev66`), con pruebas y corrida real >400 s en verde. · prioridad: alta · urgencia: alta

- [ ] `SG-77` — **Auditor automático de malas configuraciones de proyectos en `doctor`, `problemas` y `alta`.** Plan en `Agente/planes/plan-colab-stall-y-validador-config-2026-12-23.md`. Evidencia (2026-12-23): `doctor` (16 checks) no valida `[[registro.proyectos]]` ni pesos de tar (`PROYECTO TASKS` subió 95,8 MB / 61 s en `overflow.log:1798040407`); proyectos nuevos pueden nacer en `dev`, sin `.sqlx/`, sin `[profile.dev]`/`--bin` o con carpetas >20 MB sin ignorar. Hecho cuando `doctor`/`problemas` detecten automáticamente esas malas configuraciones (incl. `permanente` en `dev`, puertos fuera de `31xx`, pool BD sin acotar, carpetas >20 MB y `R:` montado sin uso) y `alta --aplicar` genere fichas óptimas por defecto, con pruebas y `docs-sync`. · prioridad: media · urgencia: normal

## Bloqueos

- La VPS 89 está fuera de servicio desde el 2026-12-14; el taller vive en la principal (66).
  No se reabre sin decisión de la usuaria.
- El respaldo de datos de la 89 no se puede hacer (fuera de servicio).

## Planes activos

- `Agente/planes/plan-colab-stall-y-validador-config-2026-12-23.md` — `SG-76`, `SG-77` — arreglar falsos stall de Colab (`SG-53`) y añadir validador automático de malas configuraciones de proyectos.


