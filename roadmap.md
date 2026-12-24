# Roadmap — sentinela

Gate y mando del taller en un solo binario Rust (`beta 0.1.0`). Hace el corte L→R: `sentinela` es
el gate oficial desde el 2026-12-14; Sentinel, VarSense y `workspace-manager` son legacy sin uso
(§7 del área).

## Contexto

Flujo vigente (2026-12-22): `sentinela cargo` enruta solo el trabajo: `R:` local en RAM (`0,7 s`)
→ 66 caliente (`2–11 s`) → Colab Pro pool `colab-1..6` en config (6 sesiones
`taller-cpu`..`taller-cpu-6`, SG-47/SG-105; `8 vCPU` / `50 GiB` c/u, prioridades `0-5`, por delante de
`freestyle-1` e `instabox-1`) → cola 66 con `exit 76`; `--release`, `--ignored` (con
`--profile release-rapido`), targets fríos y `xwin` local van al pool. `sentinela run --colab`,
`sentinela colab up|status|stop|limpiar`, `sentinela ruta [--vivo]`, `sentinela cola` y
`sentinela uso --motores` dan mando y telemetría. El sello se firma en la 66 (`check`, `test`,
`close`); las etapas sin BD con filtro pueden desbordar al pool si la 66 está ocupada o el
target está frío y el sello se anota al volver (SG-90); suites completas, BD PostgreSQL y
`cm-heavy` siguen solo en la 66; la 89 está fuera de servicio.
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
Al cierre del 2026-12-23: `SG-63`..`SG-75` completadas y archivadas (evidencia en `Agente/completados/tareas-2026-12-23.md`); `SG-76`..`SG-87` completadas (streaming/stall de Colab, túneles con breakaway, `self-install` con Sengi, overflow sin cooldown por Infra, `run` fail-closed, guardia sin círculos, `cargo run --release` a `--colab`, validador de configs FALLA/AVISO en `doctor`/`problemas`, `precalentar` verificado en 3 proyectos y cierre útil SG-87); `doctor` con 18 comprobaciones (1 fallo preexistente de fichas en la flota, ver `problemas`). Plan urgente 2026-12-23 (`SG-105`..`SG-112`): declarar y levantar `colab-3`..`colab-6`, resumir Instabox suspendida, diagnosticar Freestyle y evitar esperas mudas en `cm-heavy`.

## Siguiente bloque

- (ninguno)

## Pendientes

- [ ] `SG-109` — **No encolar a ciegas en `cm-heavy` cuando el pool se agota: reintentar pool o avisar/fallar rápido con causa.** Plan en `Agente/planes/plan-overflow-urgente-2026-12-23.md`. Evidencia (2026-12-23): `overflow/mod.rs:118` `reencolado-66`; `cargo.rs:247` `despachar` None → `orden_remota` con `None` (cola `cm-heavy`); `esperas.log` 564 s de espera; `sentinela cola` techo 3:53:27; `overflow.log` 1798071900 `reencolado-66 150`. Hecho cuando, tras agotar el pool, `sentinela cargo` no quede mudo detrás de un holder largo; reintente el pool cada N s o falle con mensaje/exit code que nombre el holder y el motivo en ≤ N s (configurable), sin esperar hasta 4 h; prueba con 66 ocupada y pool agotado. Avance 2026-12-23 (`58ab368`): `sentinela cargo` ya reintenta el pool cada 15 s hasta `reintento_pool_s` (300 s, configurable) y falla con los motivos de salto; falta nombrar al holder de cm-heavy (PID) y la prueba en vivo con 66 ocupada y pool agotado. · prioridad: alta · urgencia: alta
- [ ] `SG-97` — **`sqlx_usa_postgres` con `[dependencies.sqlx]`, `diagnostico_config` sin AVISO falso en SQLite y `bdSqlite`/`bd = false` convergentes.** Plan en `Agente/planes/plan-correcciones-revision-tarde-2026-12-23.md`. Evidencia (2026-12-23): `cargo.rs:293-301` pone `en_sqlx=false` en la cabecera `[dependencies.sqlx]`; `diagnostico_config.rs:74` marca `cap-rust` (sqlite) como "excluido del overflow; corre `cargo sqlx prepare`"; `bdSqlite` solo se usa en `preparar.rs:159`/`entorno.rs:215`. Hecho cuando la forma tabla dé true, `cap-rust` no muestre el AVISO falso y sea apto, y `bdSqlite`/`bd = false` sean un solo interruptor; pruebas. · prioridad: media · urgencia: normal
- [ ] `SG-98` — **Hardcodes restantes (`heavy.rs` 55 %/1536/2048; `colab_vigia.rs` 2700/1200/600) a config con defaults; `sed w`/`-f` fuera de `LECTURA`.** Plan en `Agente/planes/plan-correcciones-revision-tarde-2026-12-23.md`. Evidencia (2026-12-23): `heavy.rs:285-292`; `colab_vigia.rs:12,14,166`; `lectura.rs:12-17,95-103` deja pasar `sed -n '1w /tmp/x' file` y `sed -f script` como lectura. Hecho cuando los umbrales salgan de `[cm_heavy]`/`[colab_vigia]` con los valores actuales por defecto, `sed w`/`-f` se bloqueen como no lectura y pruebas. · prioridad: media · urgencia: normal
- [ ] `SG-99` — **`doctor`/fichas: 3 FALLA conocidas (TASKS 2, separador-vst 1) y `doctor` rc=1; conteo 17/18 estable en docs.** Plan en `Agente/planes/plan-correcciones-revision-tarde-2026-12-23.md`. Evidencia (2026-12-23): `doctor` 17 checks (18 con `local_ram` activo; `ram_disco` condicional), 1 fallo fichas (3 FALLA, 25 avisos); TASKS 2 FALLA + 76 archivos sin comitear; separador-vst 1 FALLA + 1 untracked; `roadmap.md:29-30` dice 13 y 18. Hecho cuando TASKS/separador-vst corrijan sus FALLA o `dev`+`[build]` pase a AVISO, `doctor` quede 17/0 o "fallo conocido SG-93" sin rc=1 y `roadmap.md` con el conteo real. · prioridad: media · urgencia: normal
- [ ] `SG-100` — **Docs/planes al día (`roadmap` run/sha y 13→17/18, Contexto, `plan-flota-caliente` completado, `plan-coherencia` VST, `plan-colab-cache` 17/18 y sin `colab_cache_mb`, headers de archivados, residuales de proyectos).** Plan en `Agente/planes/plan-correcciones-revision-tarde-2026-12-23.md`. Evidencia (2026-12-23): `roadmap.md:22` run `51430866959` obsoleto (último `51465015679` 19:36:38, 59 s); `roadmap.md:29-30` 13 vs 18; `plan-flota-caliente…:4` "pendiente" archivado; `plan-coherencia…:90` `[ ]` VST; `plan-colab-cache…:70,75`; headers de `plan-acelerar-up…`, `plan-blindaje-cola…`, `plan-correcciones-revision…`, `plan-trabajadores-efimeros…`; residuales TASKS/separador-vst/cap-rust/MN. Hecho cuando `sentinela problemas` OK, `roadmap` sin contradicciones y `docs-sync` md5 iguales. · prioridad: media · urgencia: normal
- [ ] `SG-101` — **Flujo del agente: 41 `Start-Sleep`+`cola` en la ventana; recordar en la skill/AGENTS "lanza el pesado en segundo plano y no polles con Start-Sleep"; `sentinela cola` sugiere el siguiente paso.** Plan en `Agente/planes/plan-correcciones-revision-tarde-2026-12-23.md`. Evidencia (2026-12-23): `hist2.txt` 13:00–19:06, 41 `Start-Sleep -Seconds 110/115; sentinela cola` (SENTINELA `SCslpnXu`). Hecho cuando el historial nuevo no tenga `Start-Sleep.*sentinela cola` (o ≤2) y la skill lo diga; no es código de sentinela. · prioridad: baja · urgencia: normal
- [ ] `SG-102` — **`precalentar` con motivo de error en `motores.log`/log, verificación del cron 03:17 y re-medición de TASKS.** Plan en `Agente/planes/plan-correcciones-revision-tarde-2026-12-23.md`. Evidencia (2026-12-23): TASKS error 505/147 s (25 errores propios resueltos en WIP SG-74, sin commit; no re-medido), cap-rust error 8 s transitorio; `precalentar.rs:62` solo registra ok/error+duración; `precalentar.log` no existe en portátil ni 66 (cron `17 3 * * *` instalado, no ha corrido a las 00:41 66). Hecho cuando las filas `precalentar error` incluyan causa, `precalentar.log` exista tras 03:17 66 y TASKS esté re-medido. · prioridad: media · urgencia: normal
- [ ] `SG-103` — **`tunel.rs` test `sg66_flags_de_desacople` al día (`0x0900_0208`) y log de WMI.** Plan en `Agente/planes/plan-correcciones-revision-tarde-2026-12-23.md`. Evidencia (2026-12-23): `tunel.rs:126` `FLAGS_DESACOPLE` = `0x0900_0208` (con `CREATE_BREAKAWAY_FROM_JOB`) y `:352` espera `0x0800_0208` en test `#[cfg(windows)]`; `lanzar_wmi` (`:183-198`) ignora `log`; `f174862` solo añadió `cfg_attr`. Hecho cuando el test pase en Windows/`cargo xwin test` y `lanzar_wmi` deje rastro o el error de `abrir` incluya la causa; pruebas. · prioridad: media · urgencia: normal

- [ ] `SG-93` — **Fichas: migrar los puertos heredados fuera de 31xx al usar cada proyecto.** Decisión de la usuaria (2026-12-23): sin barrido uno a uno; la información queda como AVISO en `problemas`/`doctor` y se corrige bien cuando el agente levante o trabaje en ese proyecto. Receta en esa tarea: puerto real del servicio (vite/tauri) a 31xx + ficha (`puertos`/`build.puertos`) + túnel + reinicio verificado. Prioridad: WANDORI-OS (5177) y los VST (4173/4174/4175); proyectos en uso ahora: WANDORIUS, WANDORI-OS, los VST y cap-rust. Los FALLA estructurales están corregidos: separador-vst (`modo` dev→build) y PROYECTO TASKS (`modo` dev→build el 2026-12-23; su servicio en curso sigue en dev hasta el próximo reinicio). Quedan sus avisos de puertos (TASKS 4190/4191 tocan su `.env`) para migrarlos al usarlos.Hecho granulador-vst (4173→3173), separador-vst (4174→3174 + `modo` dev→build; verificado, sin hallazgos de config) y pulso-vst (4175→3175; `problemas` sin problemas) el 2026-12-23. WANDORI-OS: ficha migrada 5177→3177 (sin aviso de puerto) pero el reinicio queda bloqueado por dos errores `tsc` del WIP ajeno en su repo (`sidebar-content.ts`, `vst-host.ts`), ajenos al puerto. MN-Inmobiliaria migrado el 2026-12-23 en ficha y repo (5199→3199 y métricas cloudflared 20241→3198, commit `79d2eb4d` en su repo; `problemas` sin aviso de puerto) pero su reinicio quedó bloqueado por `VersionMissing(20260811000000)`: el binario embebe esa migración, ausente en `migrations/` y sin aplicar en la BD del taller ni en la del portátil (verificado con y sin recopia de BD); requiere decisión de BD de su sesión dueña. replica-sonido migrado el 2026-12-23: 5184→3184 solo en ficha (el repo no lo fija; WIP ajeno intacto) + script `preview` añadido a `interfaz/package.json` (commit `161346d` en su repo, push denegado desde este entorno rc=128); reinicio verificado (probe verde, HTTP 200 por el túnel en 127.0.0.1:3184). PROYECTO TASKS migrado el 2026-12-23: 4190/4191→3190/3191 en ficha, `.env` local y defaults limpios del repo (`vite.config.ts`, `ventana.json`, comentario de `BarraVentana`; commit `e647085` local, push bloqueado por el sello de su repo con WIP ajeno); reinicio verificado en modo build (HTTP 200 por túnel 14190). Sus constantes de escritorio (`main.rs`, `instalar.mjs`, en WIP ajeno) siguen en 4190 hasta que su sesión dueña las migre y recompilé el `.exe`. coolify-manager-rs migrado en ficha el 2026-12-23 (VITE_PORT 5180→3180; proyecto «sin servicio» para el mando, sin reinicio aplicable) y túnel de WANDORI-OS restaurado dos veces (`--solo-tunel`). Re-verificados los bloqueos sin cambios: MN sigue sin su migración `20260811000000` en `migrations/` y el WIP `tsc` de WANDORI-OS intacto (mtimes 2026-12-23 17:56/18:46). Glory-Laminal migrado el 2026-12-23: 5179→3179 en ficha y defecto de `scripts/serve-dist.mjs` (commit local en su repo; push bloqueado por su hook de sello); `up` rc=0, HTTP 200 por túnel y `problemas` sin problemas. Bloqueos re-verificados sin cambios: MN (migración `20260811000000` ausente) y WANDORI-OS (mismos dos `tsc`). · prioridad: baja · urgencia: normal

## Bloqueos

- La VPS 89 está fuera de servicio desde el 2026-12-14; el taller vive en la principal (66).
  No se reabre sin decisión de la usuaria.
- El respaldo de datos de la 89 no se puede hacer (fuera de servicio).

## Planes activos

- `Agente/planes/plan-overflow-urgente-2026-12-23.md` — `SG-105`..`SG-112` — overflow urgente (tarde 2026-12-23): 6 Colabs, Instabox resumible, Freestyle diagnosticado, waiter de 66 cancelado, cola sin esperas mudas y docs.
- `Agente/planes/plan-correcciones-revision-tarde-2026-12-23.md` — `SG-94`..`SG-104` — correcciones de la revisión de sentinela y flujo (tarde 2026-12-23): self-install, Colab, guardia, sqlx, hardcodes, doctor/fichas, docs/planes, flujo, precalentar, túnel y política de sellos.



