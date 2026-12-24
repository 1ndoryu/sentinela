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
y portátil (`build-exe.yml` run `51491351149`, SG-98; se actualiza con cada `self-install`);
guard en `bloqueo`, hooks globales y `PreToolUse` activos. En OpenCode V2 el plugin local
`sentinela.guardia` (`~/.config/opencode/plugins/sentinela-guardia.js`, hooks `execute.before` y
`shell.create.before` → `sentinela guardia hook-claude`) bloquea `shell` directo, `tools.shell`
dentro de `execute` y el shell directo de la API/UI (`POST /api/session/{id}/shell`); se versiona
en `scripts/guardia-opencode.js` y se instala con `sentinela guardia instalar-opencode`.
Tareas de guard, cuota, `sentinela run`, RAM y skill cerradas; `doctor` añade `ram_disco` (avisó `FALLA` al medir 0.94 GB < umbral
de 1.0 GB; al cierre `OK`, 13 comprobaciones y 0 fallos). Beta: todo error o falso positivo en uso real se corrige aquí en la misma tarea.
Al cierre del 2026-12-23: `SG-63`..`SG-75` completadas y archivadas (evidencia en `Agente/completados/tareas-2026-12-23.md`); `SG-76`..`SG-87` completadas (streaming/stall de Colab, túneles con breakaway, `self-install` con Sengi, overflow sin cooldown por Infra, `run` fail-closed, guardia sin círculos, `cargo run --release` a `--colab`, validador de configs FALLA/AVISO en `doctor`/`problemas`, `precalentar` verificado en 3 proyectos y cierre útil SG-87); `doctor` con 17 comprobaciones y 0 fallos (SG-99; 18 solo con `local_ram` activo; las FALLA de fichas de TASKS/separador-vst ya no existen). Plan urgente 2026-12-23 (`SG-105`..`SG-112`): declarar y levantar `colab-3`..`colab-6`, resumir Instabox suspendida, diagnosticar Freestyle y evitar esperas mudas en `cm-heavy`.

## Siguiente bloque

- (ninguno)

## Pendientes


- [ ] `SG-93` — **Fichas: migrar los puertos heredados fuera de 31xx al usar cada proyecto.** Decisión de la usuaria (2026-12-23): sin barrido uno a uno; la información queda como AVISO en `problemas`/`doctor` y se corrige bien cuando el agente levante o trabaje en ese proyecto. Receta en esa tarea: puerto real del servicio (vite/tauri) a 31xx + ficha (`puertos`/`build.puertos`) + túnel + reinicio verificado. Prioridad: WANDORI-OS (5177) y los VST (4173/4174/4175); proyectos en uso ahora: WANDORIUS, WANDORI-OS, los VST y cap-rust. Los FALLA estructurales están corregidos: separador-vst (`modo` dev→build) y PROYECTO TASKS (`modo` dev→build el 2026-12-23; su servicio en curso sigue en dev hasta el próximo reinicio). Quedan sus avisos de puertos (TASKS 4190/4191 tocan su `.env`) para migrarlos al usarlos.Hecho granulador-vst (4173→3173), separador-vst (4174→3174 + `modo` dev→build; verificado, sin hallazgos de config) y pulso-vst (4175→3175; `problemas` sin problemas) el 2026-12-23. WANDORI-OS: ficha migrada 5177→3177 (sin aviso de puerto) pero el reinicio queda bloqueado por dos errores `tsc` del WIP ajeno en su repo (`sidebar-content.ts`, `vst-host.ts`), ajenos al puerto. MN-Inmobiliaria migrado el 2026-12-23 en ficha y repo (5199→3199 y métricas cloudflared 20241→3198, commit `79d2eb4d` en su repo; `problemas` sin aviso de puerto) pero su reinicio quedó bloqueado por `VersionMissing(20260811000000)`: el binario embebe esa migración, ausente en `migrations/` y sin aplicar en la BD del taller ni en la del portátil (verificado con y sin recopia de BD); requiere decisión de BD de su sesión dueña. replica-sonido migrado el 2026-12-23: 5184→3184 solo en ficha (el repo no lo fija; WIP ajeno intacto) + script `preview` añadido a `interfaz/package.json` (commit `161346d` en su repo, push denegado desde este entorno rc=128); reinicio verificado (probe verde, HTTP 200 por el túnel en 127.0.0.1:3184). PROYECTO TASKS migrado el 2026-12-23: 4190/4191→3190/3191 en ficha, `.env` local y defaults limpios del repo (`vite.config.ts`, `ventana.json`, comentario de `BarraVentana`; commit `e647085` local, push bloqueado por el sello de su repo con WIP ajeno); reinicio verificado en modo build (HTTP 200 por túnel 14190). Sus constantes de escritorio (`main.rs`, `instalar.mjs`, en WIP ajeno) siguen en 4190 hasta que su sesión dueña las migre y recompilé el `.exe`. coolify-manager-rs migrado en ficha el 2026-12-23 (VITE_PORT 5180→3180; proyecto «sin servicio» para el mando, sin reinicio aplicable) y túnel de WANDORI-OS restaurado dos veces (`--solo-tunel`). Re-verificados los bloqueos sin cambios: MN sigue sin su migración `20260811000000` en `migrations/` y el WIP `tsc` de WANDORI-OS intacto (mtimes 2026-12-23 17:56/18:46). Glory-Laminal migrado el 2026-12-23: 5179→3179 en ficha y defecto de `scripts/serve-dist.mjs` (commit local en su repo; push bloqueado por su hook de sello); `up` rc=0, HTTP 200 por túnel y `problemas` sin problemas. Bloqueos re-verificados sin cambios: MN (migración `20260811000000` ausente) y WANDORI-OS (mismos dos `tsc`). Re-verificado 2026-12-24 (cierre del barrido): `sentinela problemas` sin avisos de puerto y `doctor` 17/0: todas las fichas estan en 31xx. TASKS escritorio: constantes PUERTO_BACKEND 4190->3190 aplicadas en `main.rs` e `instalar.mjs` sobre su arbol WIP (sin commit: las integra su sesion duena al commitear y recompilar el .exe). Glory-Laminal: commit del puerto pusheado tras `sentinela check` en su repo (ef10167). WANDORI-OS: tunel reparado (up --solo-tunel) y probe verde; el front no es verificable hoy (replica sin node_modules y VM de Colab sin tsc; los dos errores tsc originales ya no existen como ficheros, reestructurados por su duena): su duena lo compila en el proximo up. MN-Inmobiliaria: sin cambios (migracion 20260811000000 sigue ausente; decision de BD de su duena). · prioridad: baja · urgencia: normal

- [ ] `SG-118` — **P0: `ruta_es_test` y padres `#[cfg(test)] mod X;` (P0-1).** Hecho cuando `tests_*.rs`, `e2e.rs` y módulos declarados con `#[cfg(test)] mod X;` en su padre se reconozcan como prueba en `check` parcial y completo (sin excluir `seguridad.rs` por nombre), con tests de `RESTAURANTE`, `plugin-base` y `glory-web`; `sentinela check` en `sentinela/` en 0.
- [ ] `SG-119` — **P0: `higiene-cargo` sin falso positivo de `resolver` y con `lto = true`/fat+cgu1 (P0-2, P0-5).** Hecho cuando un crate suelto edition 2021/2024 no avise por `resolver`, `lto = true` cuente como `fat` y `fat + codegen-units = 1` sin `release-rapido` avise; tests; `sentinela check` en `sentinela/` en 0.
- [ ] `SG-120` — **P0: `sql-interpolado` en Rust (`format!` con `{var}`/`{}` y multilínea) (P0-3).** Hecho cuando `format!("SELECT ... {filter}")` y `format!("SELECT ... {}", id)` (una o varias líneas) disparen y `{COLUMNAS}` constante no; fixtures y tests; `sentinela check` en `sentinela/` en 0.
- [ ] `SG-121` — **P0: `shell-interpolado` multilínea/PowerShell/cmd + `shell-remoto-interpolado` (P0-4).** Hecho cuando se corrija el ancla `$`, `Command::new` multilínea con `-c`/`-Command`/`/C`, `-ExecutionPolicy Bypass` y `ssh.execute(&format!(...))` sin `sh_quote` disparen, y `sh_quote(...)`/constante pasen; fixtures y tests; `sentinela check` en `sentinela/` en 0.
- [ ] `SG-122` — **P0: supresiones de seguridad en dos niveles + `#![allow(` + fin de legacy en líneas nuevas (P0-6, P0-7).** Hecho cuando las insuprimibles absolutas ignoren `sentinela-ok`/`sentinel-disable*`/`sentinela.toml`, las de línea auditada solo admitan `sentinela-ok` con motivo ≥15 y salgan en `check`/`close`, `#![allow(` dispare en `supresion-sin-justificacion`, y `close`/hook bloqueen marcas legacy nuevas; tests; `sentinela check` en `sentinela/` en 0.
- [ ] `SG-123` — **P0: invalidación real de sellos por `SENTINELA_BUILD_HASH` + `unsafe`/`spawn_blocking` (P0-8, P0-9).** Hecho cuando `build.rs` inyecte hash de build en `Huella`/`Sello` (cambiando el hash al cambiar reglas), `unsafe trait`/`extern`/`#[unsafe(` exijan `// SAFETY:`, y `block-en-async-rs` rastree bloques `spawn_blocking` multilínea; tests; `sentinela check` en `sentinela/` en 0.
- [ ] `SG-129` — **P2: `--solo-nuevo` vía `Manifiesto`, auditoría ampliada de `close` y perfilado de `check --all` (P2-3, P2-4, P2-5).** Hecho cuando `Manifiesto` lleve rangos de líneas añadidas desde el portátil para `--solo-nuevo`, `close` reporte `sentinela-ok`/`#[allow]` nuevos del diff, y se mida `analizar_uno` antes de decidir si hace falta caché por archivo; tests; `sentinela check` en `sentinela/` en 0. Depende de `SG-123`; su parte a/b habilita `SG-124`..`SG-127` en modo solo-tocado.
- [ ] `SG-124` — **P1: `cors-abierto-rs`, `permisos-inseguros-shell` y `tauri-seguridad` (P1-4, P1-5, P1-6).** Hecho cuando `CorsLayer::permissive()`/`allow_origin(Any)`, `chmod 777`/`0o777`, `csp: null`, `withGlobalTauri: true`, `remote.urls` y claves JSON duplicadas disparen y `glory-web` pase; fixtures y tests; activadas en modo solo-tocado (`--solo-nuevo`) sobre repos con deuda y en `check` completo en `sentinela/` (0). Depende de `SG-129`.
- [ ] `SG-125` — **P1: `panico-en-produccion-rs` y `resultado-ignorado-rs` (P1-1, P1-7).** Hecho cuando `.unwrap()`/`.expect()`/`panic!`/`unreachable!` (sin duplicar `todo!`/`unimplemented!`) y `let _ =` sobre I/O/proceso/BD/red sin motivo disparen en producción; fixtures y tests; dogfooding en `sentinela/` (0) y deuda heredada de los proyectos medida en modo solo-tocado sin bloquear. Depende de `SG-129`.
- [ ] `SG-126` — **P1: `cliente-http-por-llamada-rs` y `std::fs`/`Command`/`reqwest::blocking` en `block-en-async-rs` (P1-2, P1-3).** Hecho cuando `Client::new()`/`builder()` en función, `reqwest::get(`, `DefaultBodyLimit::disable()` y `std::fs::` en `async fn` fuera de `spawn_blocking` disparen; `OnceLock`+`.timeout` y `spawn_blocking` multilínea pasen; fixtures y tests; dogfooding en `sentinela/` (0) y deuda heredada medida sin bloquear. Depende de `SG-129`.
- [ ] `SG-127` — **P1: `test-sin-asercion` + deps en `higiene-cargo` + `cargo-lock-duplicado` informativo (P1-8, P1-9).** Hecho cuando `#[test]` sin aserción dispare en `test-desactivado-o-vacio`, `higiene-cargo` avise `tokio = full`/`reqwest` default al tocar `Cargo.toml`, y `problemas`/`audit` listen duplicados pesados de `Cargo.lock` y falta de `[lints.clippy]` sin bloquear `check`; tests; dogfooding en `sentinela/` (0 en `check`; duplicados informativos). Depende de `SG-129`.
- [ ] `SG-128` — **P2: sugerencias completas/visibles, hoja `--para-agentes` y telemetría de reglas (P2-1, P2-2, P2-6).** Hecho cuando el test de `sugerencias.rs` cubra `DE_ARBOL`, `imprimir_compacto` muestre sugerencias, `explicar` enseñe `malo`/`bueno`, `sentinela reglas --para-agentes` quepa en ≤3k tokens y `audit --reglas` mida disparos/supresiones; tests; `sentinela check` en `sentinela/` en 0.
- [ ] `SG-130` — **P3: features mínimas, perfiles, linker/sccache en ejecutor, duplicados accionables y `[lints]` + `clippy.toml` (P3-1..P3-5).** Hecho cuando los 9 proyectos bajen `tokio = full`, `glory-agent` pase a `rustls-tls`, perfiles `fat`+cgu1 tengan `thin`/`release-rapido`, `lld`/`sccache` queden en el entorno ejecutor (66/Colab), bajen duplicados de `reqwest`/`toml` medidos y el rollout de lints incluya `clippy.toml`; medición antes/después por proyecto.

## Bloqueos

- La VPS 89 está fuera de servicio desde el 2026-12-14; el taller vive en la principal (66).
  No se reabre sin decisión de la usuaria.
- El respaldo de datos de la 89 no se puede hacer (fuera de servicio).

## Planes activos

- `Agente/planes/plan-correcciones-revision-tarde-2026-12-23.md` — `SG-94`..`SG-104` — correcciones de la revisión de sentinela y flujo (tarde 2026-12-23): self-install, Colab, guardia, sqlx, hardcodes, doctor/fichas, docs/planes, flujo, precalentar, túnel y política de sellos.
- `Agente/planes/plan-reglas-era-ia-2026-12-23.md` — `SG-118`..`SG-130` — aplicar por etapas las propuestas de reglas de la era IA (P0 falsos positivos/bypasses/sellos, solo-tocado, P1 seguridad/reglas, P2 ergonomía, P3 compilación), con dogfooding en sentinela y deuda heredada no bloqueante.



