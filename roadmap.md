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
y portátil (`build-exe.yml` run `51430866959 (run `build-exe.yml` del cierre SG-76..SG-87)`);
guard en `bloqueo`, hooks globales y `PreToolUse` activos. En OpenCode V2 el plugin local
`sentinela.guardia` (`~/.config/opencode/plugins/sentinela-guardia.js`, hooks `execute.before` y
`shell.create.before` → `sentinela guardia hook-claude`) bloquea `shell` directo, `tools.shell`
dentro de `execute` y el shell directo de la API/UI (`POST /api/session/{id}/shell`); se versiona
en `scripts/guardia-opencode.js` y se instala con `sentinela guardia instalar-opencode`.
Tareas de guard, cuota, `sentinela run`, RAM y skill cerradas; `doctor` añade `ram_disco` (avisó `FALLA` al medir 0.94 GB < umbral
de 1.0 GB; al cierre `OK`, 13 comprobaciones y 0 fallos). Beta: todo error o falso positivo en uso real se corrige aquí en la misma tarea.
Al cierre del 2026-12-23: `SG-63`..`SG-75` completadas y archivadas (evidencia en `Agente/completados/tareas-2026-12-23.md`); `SG-76`..`SG-87` completadas (streaming/stall de Colab, túneles con breakaway, `self-install` con Sengi, overflow sin cooldown por Infra, `run` fail-closed, guardia sin círculos, `cargo run --release` a `--colab`, validador de configs FALLA/AVISO en `doctor`/`problemas`, `precalentar` verificado en 3 proyectos y cierre útil SG-87); `doctor` con 18 comprobaciones (1 fallo preexistente de fichas en la flota, ver `problemas`).

## Siguiente bloque

- (ninguno)

## Pendientes












- [ ] `SG-88` — **Desbloquear `sqlx` sin Postgres en `overflow` (`cap-rust`, `PROYECTO TASKS`, `WANDORI-OS`).** Plan en `Agente/planes/plan-cero-colas-2026-12-23.md`. Evidencia (2026-12-23): `cap-rust` (`sqlite`, 0 macros `query!`, sin `.sqlx/`) quedó bloqueado al 100 % del overflow y retuvo `cm-heavy` 907 s con Colab libre; `PROYECTO TASKS` y `WANDORI-OS` (28 macros `query!`, sin `.sqlx/` en raíz) también quedan bloqueados. Hecho cuando `usa_bd()`/`overflow::apto()` solo exijan Postgres si hay feature `postgres` o `bd = true`/`basedatos`, `cap-rust` tenga `bd = false` en `config.toml`, se revise `.sqlx/` en `PROYECTO TASKS`/`WANDORI-OS` y pasen las pruebas unitarias. · prioridad: alta · urgencia: alta

- [ ] `SG-89` — **Reconocer `--test <archivo>` como test acotado en `tiene_filtro()` para desborde a Colab.** Plan en `Agente/planes/plan-cero-colas-2026-12-23.md`. Evidencia (2026-12-23): `cargo.rs:183-194` incluye `--test` en flags ignorados, bloqueando el overflow de los 8 proyectos con `test-archivo = "sentinela cargo test --test <archivo>"`. Hecho cuando `--test <nombre>` cuente como filtro válido en `tiene_filtro()` (manteniendo el candado `SG-12` para `cargo test` sin filtro ni `--test`), con pruebas unitarias. · prioridad: alta · urgencia: alta

- [ ] `SG-90` — **Desborde al pool en `sentinela test <filtro>` y etapas sin BD de `sentinela check` cuando la 66 está ocupada.** Plan en `Agente/planes/plan-cero-colas-2026-12-23.md`. Evidencia (2026-12-23): `sentinela test sg84_scripts` esperó 864 s en `cm-heavy` detrás de `cap-rust` con `colab-1`/`colab-2` ociosos porque `prueba.rs:146-159` nunca pasa por `overflow::despachar`. Hecho cuando `sentinela test <filtro>` y etapas `CargoCheck`/`TestsCrate` filtrado/`Clippy` sin BD desborden a Colab ante cola/target frío anotando el sello al volver, manteniendo pruebas con Postgres en la 66, con pruebas unitarias. · prioridad: alta · urgencia: alta

- [ ] `SG-91` — **Bajar `umbral_cola_s` (`15` → `5` s) y recuperar RAM reservada sin uso de `R:` local.** Plan en `Agente/planes/plan-cero-colas-2026-12-23.md`. Evidencia (2026-12-23): portátil de 16 GB con `0,65–1,1 GB` libres nunca alcanza la guarda `4,0 GB` de `R:` (0 % uso real mientras reserva 2 GB) y `umbral_cola_s = 15` retrasa cada salto a Colab. Hecho cuando `umbral_cola_s` quede en `5` s en `config.toml` y `local_ram` desmonte/evite retener 2 GB muertos bajo guarda insuficiente. · prioridad: media · urgencia: normal

- [ ] `SG-92` — **Añadir `cut` y `sed` en modo lectura (sin `-i`) a `LECTURA` de `sentinela run`.** Plan en `Agente/planes/plan-cero-colas-2026-12-23.md`. Evidencia (`esperas.log`, 2026-12-23): `sed -n 35,75p ...` y `bash -c 'ps ... | grep ... | cut ... | head -8'` entraron a `cm-heavy` y esperaron cola detrás de `cap-rust`. Hecho cuando ambos pasen sin `cm-heavy` manteniendo bloqueado `sed -i`, con pruebas unitarias en `lectura.rs`. · prioridad: media · urgencia: normal

- [ ] `SG-93` — **Fichas: migrar los puertos heredados fuera de 31xx al usar cada proyecto.** Decisión de la usuaria (2026-12-23): sin barrido uno a uno; la información queda como AVISO en `problemas`/`doctor` y se corrige bien cuando el agente levante o trabaje en ese proyecto. Receta en esa tarea: puerto real del servicio (vite/tauri) a 31xx + ficha (`puertos`/`build.puertos`) + túnel + reinicio verificado. Prioridad: WANDORI-OS (5177) y los VST (4173/4174/4175); proyectos en uso ahora: WANDORIUS, WANDORI-OS, los VST y cap-rust. Los FALLA estructurales restantes (PROYECTO TASKS permanente+dev y dev+`[build]`; separador-vst dev+`[build]`) se corrigen igual al usarlos: quitar el modo o el bloque. · prioridad: baja · urgencia: normal

## Bloqueos

- La VPS 89 está fuera de servicio desde el 2026-12-14; el taller vive en la principal (66).
  No se reabre sin decisión de la usuaria.
- El respaldo de datos de la 89 no se puede hacer (fuera de servicio).

## Planes activos

- `Agente/planes/plan-cero-colas-2026-12-23.md` — `SG-88`..`SG-92` — cero colas con 2–3 agentes en paralelo (`66` + `colab-1` + `colab-2`): desbloqueo de `sqlx` sin Postgres, `--test <archivo>` en `tiene_filtro()`, overflow en `sentinela test <filtro>`, `umbral_cola_s = 5` / `R:` y lecturas `sed -n`/`cut`.


