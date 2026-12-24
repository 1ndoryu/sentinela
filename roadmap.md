# Roadmap — sentinela

Gate y mando del taller en un solo binario Rust (`beta 0.1.0`). Hace el corte L→R: `sentinela` es
el gate oficial desde el 2026-12-14; Sentinel, VarSense y `workspace-manager` son legacy sin uso
(§7 del área).

## Contexto

Flujo vigente (2026-12-22): `sentinela cargo` enruta solo el trabajo: `R:` local en RAM (`0,7 s`)
→ 66 caliente (`2–11 s`) → Colab Pro pool `colab-1..6` en config (2 sesiones vivas hoy,
`taller-cpu` y `taller-cpu-2`: la cuenta admite 2 asignaciones High-RAM simultáneas y las demás
dice `Allocation refused`; SG-131 salta las sin sesión viva y SG-132 las reconcile en docs/`doctor`/`ruta`;
`8 vCPU` / `50 GiB` c/u, prioridades `0-5`, por delante de `freestyle-1` e `instabox-1`) → cola 66 con `exit 76`; `--release`, `--ignored` (con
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
Auditoría 2026-12-24: pool Colab con 2 sesiones activas y 4 configuradas sin sesión; guardia con bypass en `run --colab`; `run --out` pierde stderr y contamina en Colab; overflow a Freestyle con tar de 789 MB (`config/backups`) y `scp` sin timeout; `precalentar` con cron viejo; WANDORI-OS y PROYECTO TASKS con túnel caído; `status` global en 32–40 s. Informe en `Agente/documentacion/auditorias/auditoria-taller-2026-12-24.md`; plan `SG-131`..`SG-141` cerrado el 2026-12-24 (evidencia en `Agente/completados/tareas-2026-12-24.md`, plan archivado). `SG-142` (build-web) cerrado el 2026-12-24: una llamada remota por producto, huella de entradas en el manifest, tiempos por fase y `--lote` con concurrencia limitada a sesiones Colab vivas; evidencia en `tareas-2026-12-24.md` y commit `a70f070` de `plugin-base`.

## Siguiente bloque

- (ninguno)

## Pendientes


- [ ] `SG-143` — **`run --colab`: re-extraer la capa `ref` tras invalidar la caché de `src` y arreglar `colab stop` FAIL.** La extracción de `src` borra `/content/ws/<id>` (incluido `ref/`) pero deja `/content/.sentinela-ref-*.ok`, así que `ref` no se re-extrae y falla `include_bytes!("../../../ref/modelos/nmp.onnx")` en `replica-sonido`; `sentinela colab stop` devuelve `FAIL` y deja sesiones activas. Detalle y criterio de hecho en `Agente/documentacion/operacion/fallo-run-colab-ref-2026-12-24.md`. · prioridad: alta · urgencia: normal
- [ ] `SG-93` — **Fichas: migrar los puertos heredados fuera de 31xx al usar cada proyecto.** Decisión de la usuaria (2026-12-23): sin barrido uno a uno; la información queda como AVISO en `problemas`/`doctor` y se corrige bien cuando el agente levante o trabaje en ese proyecto. Receta en esa tarea: puerto real del servicio (vite/tauri) a 31xx + ficha (`puertos`/`build.puertos`) + túnel + reinicio verificado. Prioridad: WANDORI-OS (5177) y los VST (4173/4174/4175); proyectos en uso ahora: WANDORIUS, WANDORI-OS, los VST y cap-rust. Los FALLA estructurales están corregidos: separador-vst (`modo` dev→build) y PROYECTO TASKS (`modo` dev→build el 2026-12-23; su servicio en curso sigue en dev hasta el próximo reinicio). Quedan sus avisos de puertos (TASKS 4190/4191 tocan su `.env`) para migrarlos al usarlos.Hecho granulador-vst (4173→3173), separador-vst (4174→3174 + `modo` dev→build; verificado, sin hallazgos de config) y pulso-vst (4175→3175; `problemas` sin problemas) el 2026-12-23. WANDORI-OS: ficha migrada 5177→3177 (sin aviso de puerto) pero el reinicio queda bloqueado por dos errores `tsc` del WIP ajeno en su repo (`sidebar-content.ts`, `vst-host.ts`), ajenos al puerto. MN-Inmobiliaria migrado el 2026-12-23 en ficha y repo (5199→3199 y métricas cloudflared 20241→3198, commit `79d2eb4d` en su repo; `problemas` sin aviso de puerto) pero su reinicio quedó bloqueado por `VersionMissing(20260811000000)`: el binario embebe esa migración, ausente en `migrations/` y sin aplicar en la BD del taller ni en la del portátil (verificado con y sin recopia de BD); requiere decisión de BD de su sesión dueña. replica-sonido migrado el 2026-12-23: 5184→3184 solo en ficha (el repo no lo fija; WIP ajeno intacto) + script `preview` añadido a `interfaz/package.json` (commit `161346d` en su repo, push denegado desde este entorno rc=128); reinicio verificado (probe verde, HTTP 200 por el túnel en 127.0.0.1:3184). PROYECTO TASKS migrado el 2026-12-23: 4190/4191→3190/3191 en ficha, `.env` local y defaults limpios del repo (`vite.config.ts`, `ventana.json`, comentario de `BarraVentana`; commit `e647085` local, push bloqueado por el sello de su repo con WIP ajeno); reinicio verificado en modo build (HTTP 200 por túnel 14190). Sus constantes de escritorio (`main.rs`, `instalar.mjs`, en WIP ajeno) siguen en 4190 hasta que su sesión dueña las migre y recompilé el `.exe`. coolify-manager-rs migrado en ficha el 2026-12-23 (VITE_PORT 5180→3180; proyecto «sin servicio» para el mando, sin reinicio aplicable) y túnel de WANDORI-OS restaurado dos veces (`--solo-tunel`). Re-verificados los bloqueos sin cambios: MN sigue sin su migración `20260811000000` en `migrations/` y el WIP `tsc` de WANDORI-OS intacto (mtimes 2026-12-23 17:56/18:46). Glory-Laminal migrado el 2026-12-23: 5179→3179 en ficha y defecto de `scripts/serve-dist.mjs` (commit local en su repo; push bloqueado por su hook de sello); `up` rc=0, HTTP 200 por túnel y `problemas` sin problemas. Bloqueos re-verificados sin cambios: MN (migración `20260811000000` ausente) y WANDORI-OS (mismos dos `tsc`). Re-verificado 2026-12-24 (cierre del barrido): `sentinela problemas` sin avisos de puerto y `doctor` 17/0: todas las fichas estan en 31xx. TASKS escritorio: constantes PUERTO_BACKEND 4190->3190 aplicadas en `main.rs` e `instalar.mjs` sobre su arbol WIP (sin commit: las integra su sesion duena al commitear y recompilar el .exe). Glory-Laminal: commit del puerto pusheado tras `sentinela check` en su repo (ef10167). WANDORI-OS: tunel reparado (up --solo-tunel) y probe verde; el front no es verificable hoy (replica sin node_modules y VM de Colab sin tsc; los dos errores tsc originales ya no existen como ficheros, reestructurados por su duena): su duena lo compila en el proximo up. MN-Inmobiliaria: sin cambios (migracion 20260811000000 sigue ausente; decision de BD de su duena). Re-verificado 2026-12-24: WANDORI-OS y PROYECTO TASKS con túnel caído (banner exchange); ver SG-138. · prioridad: baja · urgencia: normal
- [ ] `SG-102` — **`precalentar` con motivo de error en `motores.log`/log, verificación del cron 03:17 y re-medición de TASKS.** Hecho cuando las filas `precalentar error` incluyan la causa (p. ej. `error:101`/timeout) y `precalentar.log` exista tras la corrida de las 03:17 66; `precalentar --todos` con TASKS corregido (o su fallo propio documentado). · prioridad: media · urgencia: normal


## Bloqueos

- La VPS 89 está fuera de servicio desde el 2026-12-14; el taller vive en la principal (66).
  No se reabre sin decisión de la usuaria.
- El respaldo de datos de la 89 no se puede hacer (fuera de servicio).
- `SG-130` (residual P3, justificado al archivar el plan era-IA): quedan `tokio = full` en coolify-manager-rs y KAMPLES (reverificar con un `cargo check` con la 66 libre; la edicion se revirtio tras timeout), WANDORI-OS y PROYECTO TASKS (WIP de sus sesiones duenas), MN-Inmobiliaria/RESTAURANTE/WANDORIUS (templates glory, al usarlos), perfiles P3-2 y duplicados P3-4. Desbloqueo: cada sesion duena al trabajar su proyecto, con `cargo tree`/check antes-despues.

## Planes activos

- `Agente/planes/plan-correcciones-revision-tarde-2026-12-23.md` — `SG-94`..`SG-104` — correcciones de la revisión de sentinela y flujo (tarde 2026-12-23): self-install, Colab, guardia, sqlx, hardcodes, doctor/fichas, docs/planes, flujo, precalentar, túnel y política de sellos.



