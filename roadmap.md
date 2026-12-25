# Roadmap — sentinela

Gate y mando del taller en un solo binario Rust (`beta 0.1.0`). Hace el corte L→R: `sentinela` es
el gate oficial desde el 2026-12-14; Sentinel, VarSense y `workspace-manager` son legacy sin uso
(§7 del área).

## Contexto

Flujo vigente (2026-12-22): `sentinela cargo` enruta solo el trabajo: `R:` local en RAM (`0,7 s`)
→ 66 caliente (`2–11 s`) → Colab Pro pool `colab-1..2` en config (2 sesiones vivas,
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
Auditoría 2026-12-24: pool Colab con 2 sesiones activas y 4 configuradas sin sesión; guardia con bypass en `run --colab`; `run --out` pierde stderr y contamina en Colab; overflow a Freestyle con tar de 789 MB (`config/backups`) y `scp` sin timeout; `precalentar` con cron viejo; WANDORI-OS y PROYECTO TASKS con túnel caído; `status` global en 32–40 s. Informe en `Agente/documentacion/auditorias/auditoria-taller-2026-12-24.md`; plan `SG-131`..`SG-141` cerrado el 2026-12-24 (evidencia en `Agente/completados/tareas-2026-12-24.md`, plan archivado). `SG-142` (build-web) cerrado el 2026-12-24: una llamada remota por producto, huella de entradas en el manifest, tiempos por fase y `--lote` con concurrencia limitada a sesiones Colab vivas; evidencia en `tareas-2026-12-24.md` y commit `a70f070` de `plugin-base`. Auditoría 2026-12-24-b: informe en `Agente/documentacion/auditorias/auditoria-taller-2026-12-24-b.md`; hallazgos P1 (`run --colab --out` clasifica éxitos como `infra` y abre cooldown), P2 (`precalentar` WANDORIUS/`glory-harness`, túnel de `replica-sonido`, `tar`/websocket en Colab) y P3 (6 vs 2 sesiones, `R:` con poca memoria, esperas de `cm-heavy`) corregidos en `SG-145`..`SG-151` (cerrados 2026-12-24; evidencia en `Agente/completados/tareas-2026-12-24.md`); plan archivado. Auditoría 2026-12-24-c: informe en `Agente/documentacion/auditorias/auditoria-taller-2026-12-24-c.md`; `SG-152` (`config doctor`/`doctor` aceptan `[local_ram]` y validan claves raíz) y `SG-153` (`run --colab` asegura la sesión antes de `correr_celda` tras un reintento por infra) cerrados 2026-12-24; evidencia en `tareas-2026-12-24.md`; plan archivado. Revisión del reporte de Colab (`SG-154`..`SG-156`) cerrada 2026-12-24: informe `Agente/documentacion/auditorias/revision-reporte-colab-2026-12-24.md`; `run --colab` sincroniza Mutagen, caché grande de `src`/`ref` verifica el remoto y `versiones` de `replica-sonido` vuelve a sincronizarse; evidencia en `tareas-2026-12-24.md`; plan archivado. Auditoría 2026-12-24-d: informe en `Agente/documentacion/auditorias/auditoria-taller-2026-12-24-d.md`; `ruta` separa `colab-gpu` del enrutado normal, `causa_en_cola` ignora líneas sin alfanuméricos, el slot de GPU se etiqueta `colab-gpu` y `transmitir` conserva stderr (`SG-158`..`SG-161`).
Observaciones taller/Colab 2026-12-24/25 (`replica-sonido`, NN-0): `run --colab-gpu` antes de `094cc9a` devolvía `todas las sesiones Colab del pool ocupadas tras 300 s de espera` (la sesión `taller-gpu` no existía; resuelto al crearla bajo demanda); `ruta` mostraba `(colab) | run --colab` para GPU y el slot `cmd=colab` (corregido en SG-158/SG-160); `base64 -w0` en una línea devolvió RC=1 con 0 bytes y sin mensaje (stderr perdido; corregido en SG-161); primer build en `taller-gpu` recién creado falló con `tar (child): /content/src.tar.gz: Cannot open: No such file or directory` y `error: could not find Cargo.toml in /content/ws/replica-sonido` (el reintento funcionó); `colab status` mostró asignaciones huérfanas `[?]` y `colab limpiar` las liberó (`huerfanas=1`); `run -- <ruta absoluta>` se rechaza y hubo que envolver en `bash -lc 'B=<ruta>; "$B" …'`; `run --colab-gpu --out ... -- echo hola` se rechaza RC=75 (`es lectura pura`), comportamiento esperado. Detalle en `Agente/documentacion/auditorias/observaciones-colab-nn0-2026-12-25.md`.

## Siguiente bloque

- (ninguno)

## Pendientes

- [ ] `SG-157` — **Soporte `run --colab-gpu` (T4) y sesión `taller-gpu` con auto-apagado 20 min.** Añadir trabajador `colab-gpu` (`tipo = "colab-gpu"`, `gpu = "T4"`), flag `--colab-gpu` en `run`, creación `colab new -s taller-gpu --gpu T4`, exclusión del enrutado normal de `cargo` y vigilancia con umbral de 20 min. Hecho cuando `sentinela run --colab-gpu -- python3 -c "import torch; print(torch.cuda.is_available())"` devuelva `True` en `< 30 s` de arranque, con pruebas y gate verdes. · medido 2026-12-24: `cuda True` / `Tesla T4`, RC=0, 84,7 s en frío (creando sesión) y 62,3 s en caliente; el criterio `< 30 s` no se cumple. · prioridad: alta · urgencia: inmediata
- [ ] `SG-163` — **`run --colab`/`--colab-gpu` corrompe salidas grandes (duplica bloques) y `--out` lo oculta con RC=0.** Evidencia 2026-12-24/25 (`replica-sonido`, NN-0): tar de 2.987.728 B (`sha256 3c7f2ce4…`) con base64 remoto de 4.036.057 chars llegó por `--out` como 4.492.590 B / 4.434.244 chars, `gzip -t` RC=1 y `--out` devolvió RC=0 con sha256 del archivo corrupto; tar de 31.139.197 B (`sha256 0cd0944a…`) sin `--out` produjo 567.661 líneas base64 (546.296 únicas; 21.365 duplicadas), 32.356.660 B decodificados y `gzip -t` RC=1; bloques de 2.000.000 B descargados por separado verificaron sha256 16/16. Hecho cuando una salida de al menos 32 MB por `run --colab-gpu` (con y sin `--out`) llegue íntegra con sha256 y `gzip -t` OK, con prueba de regresión. · evidencia: [observaciones NN-0](Agente/documentacion/auditorias/observaciones-colab-nn0-2026-12-25.md) · prioridad: alta · urgencia: alta
- [ ] `SG-164` — **`sentinela colab up` no informa del rechazo de GPU cuando el slot está ocupado.** Evidencia 2026-12-24: con `[stems] gpu-t4-s-usc1f2-uzny72ctmeis | Hardware: T4` viva, `colab up` imprimió `[colab] Creating session 'taller-gpu'...` y `[colab] Session 'taller-gpu' not found.` sin error claro, y siguió creando `taller-cpu`/`taller-cpu-2`; la cuenta solo admitió una sesión GPU a la vez. Hecho cuando `colab up` detecte el slot GPU ocupado, muestre el dueño y el motivo, no intente crear `taller-gpu` y devuelva error claro (o lo omita) con prueba. · prioridad: media · urgencia: normal
- [ ] `SG-165` — **`run --colab` no sirve la capa `ref` si el comando no menciona `ref/`.** Evidencia 2026-12-24: `sentinela run --colab -- cargo build --profile release-rapido` en `replica-sonido` falló con `error: couldn't read src/analisis/onnx/../../../ref/modelos/nmp.onnx: No such file or directory (os error 2)`; con `test -f ref/modelos/nmp.onnx && cargo build ...` compiló. Hecho cuando la capa `ref` se sirva siempre que exista en el proyecto o el mensaje indique cómo pedirla, con prueba. · prioridad: media · urgencia: normal

## Bloqueos

- La VPS 89 está fuera de servicio desde el 2026-12-14; el taller vive en la principal (66).
  No se reabre sin decisión de la usuaria.
- El respaldo de datos de la 89 no se puede hacer (fuera de servicio).
- `SG-142` P2 (ensamblar el build web en remoto) queda pendiente de decisión de la usuaria; no se implementa sin ella. El commit `a70f070` de `plugin-base` sigue local por el hook de sello con WIP ajeno.
- `SG-130` (residual P3, justificado al archivar el plan era-IA): `coolify-manager-rs` (`e384ef0`, pusheado) y `KAMPLES` (`f0718f2`, pusheado) ya acotan `tokio` y pasan `sentinela cargo check`; el cambio del submódulo `glory-rs` (`5b96f44`) queda en la rama local `sg130-tokio` porque su hook de sello no tiene ficha/réplica del submódulo; quedan WANDORI-OS y PROYECTO TASKS (WIP de sus sesiones duenas), MN-Inmobiliaria/RESTAURANTE/WANDORIUS (templates glory, al usarlos), perfiles P3-2 y duplicados P3-4. Desbloqueo: cada sesion duena al trabajar su proyecto, con `cargo tree`/check antes-despues.

## Planes activos

- (ninguno)




