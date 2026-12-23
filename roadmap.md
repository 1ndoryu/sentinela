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
gate (2026-12-22): `sentinela check` `0` hallazgos; binarios nuevos instalados en 66 (`self-install`)
y portátil (`build-exe.yml` run `51257284761`, sha256 `b77596f811b8ed011ea4fb70630c441f61ea6da44e3003e2f5cd174d84f70bd7`);
guard en `bloqueo`, hooks globales y `PreToolUse` activos. En OpenCode V2 el plugin local
`sentinela.guardia` (`~/.config/opencode/plugins/sentinela-guardia.js`, hooks `execute.before` y
`shell.create.before` → `sentinela guardia hook-claude`) bloquea `shell` directo, `tools.shell`
dentro de `execute` y el shell directo de la API/UI (`POST /api/session/{id}/shell`); se versiona
en `scripts/guardia-opencode.js` y se instala con `sentinela guardia instalar-opencode`.
Tareas de guard, cuota, `sentinela run`, RAM y skill cerradas; `doctor` añade `ram_disco` (avisó `FALLA` al medir 0.94 GB < umbral
de 1.0 GB; al cierre `OK`, 13 comprobaciones y 0 fallos). Beta: todo error o falso positivo en uso real se corrige aquí en la misma tarea.

## Siguiente bloque

- (ninguno)

## Pendientes

- [ ] `SG-39` — **Cerrar SG-39: falta sellar `cargo-check` y `tests-crate` (`rust-rapido`) para la huella `ab673fc65d55`.** El código (`cff064e`) y los docs (`419cfbe`) ya están en `main`; `sentinela check --all` rc=0 (`rs=183`) y `sentinela cargo check` rc=0. `sentinela test --alcance` con los 2 módulos quedó en la cola de la 66 (holder `replica-sonido`); el `close` aislado pide `completo` por mirar 10 commits, y por §8 no se corre suite completa. Hecho cuando `sentinela test` selle esas 2 etapas y `sentinela close sentinela --tarea SG-39` dé rc=0.

- [ ] `SG-4` — **Corregir los falsos positivos de `privacidad` en rutas y versiones: la regla `ip` marca como IP una versión de varios números con puntos dentro de una ruta, y la de ruta de usuario no distingue un ejemplo de un dato real.** Evidencia (limpiador-pc, `19AA-6`, 2026-12-15): `data/decisiones.json` tenía una decisión por ruta `…\powershell\modules\sqlserver\<versión>\coreclr` (cuatro números con puntos) y `privacidad` la reportaba como `[ip]`; hubo que sustituirla por una decisión por nombre. Además `ruta-usuario-windows` bloquea datos versionados con la carpeta personal real del portátil (`C:\Users\<usuario>\…`), lo que obligó a inventar una marca propia (`%USERPROFILE%` en `src/reglas/perfil.rs` de limpiador-pc) para guardar rutas del perfil. Hecho cuando: (1) `ip` no marca un número con puntos que va pegado a un separador de ruta o a un prefijo de versión (`\`, `/`, `v`, `@`), con prueba de versión de ruta y de IP real que sigue marcándose; (2) el mensaje de `ruta-usuario-windows` nombra la alternativa (`%USERPROFILE%` o `privacidad:ignorar` en la línea) o existe una regla que admite la marca, documentada en el manual de `privacidad`; `sentinela check --all` en `sentinela` sigue en 0 y binario instalado en la 66 y el portátil. Avance 2026-12-22 (limpiador-pc): la regla `ip` aun marca jdk 25.x en rutas de decisiones (version pegada con guion a una palabra, no tras separador); recomendacion concreta: eximir tambien el caso `letra-guion-digito` en `ips()` con su prueba, junto al resto de SG-4.

- [ ] `SG-53` — **Exec de Colab sin latido: una celda atascada consume hasta 2×`timeout_s` (2400 s) sin salida local ni fila en `overflow.log`.** Evidencia (2026-12-23 00:41-00:58): `check --profile release` de `replica-sonido` en `colab-2` con el registry apartado; dos intentos rc=101 en ~20 s y el tercero colgado >13 min (procesos locales desde 00:41:35 y 00:43:59 con CPU ≈0 aún vivos a las 00:57:24; sin fila de cierre en `overflow.log` desde `1798001035`); hubo que cancelar a mano. Causa en código: `correr_celda` (`overflow/colab.rs`) corre `timeout {timeout_s} colab exec` (1200 en config) y si la salida no trae `__SENTINELA_COLAB_RC__=` reintenta la celda entera en silencio; el cliente local no tiene latido para distinguir compilación larga de stall (la sesión `colab-2` además venía recreada esa noche: `CACHE_S=221` en la corrida de renombrado). Hecho cuando: (1) una celda sin salida durante un umbral configurable se marca stall, se mata y se registra en `overflow.log` sin reintento a ciegas; (2) el cliente local muestra el progreso del LOG de la 66 mientras espera; (3) una prueba demuestra que un exec mudo agota en el umbral y no en 2×`timeout_s`.

- [ ] `SG-63` — **Acelerar `sentinela up` y el ciclo de levantar/probar proyectos en el taller ($0).** Plan en `Agente/planes/plan-acelerar-up-y-taller-2026-12-23.md`. Evidencia (2026-12-23 03:24): `sentinela up "WANDORI-OS" --sin-bd` retuvo `cm-heavy` >5 min compilando `glory-backend` en frío con 3 vCPU al 75 % (`precompilar-WANDORI-OS.log`), en silencio, sin fila en `motores.log` y bloqueando 2 trabajos en cola; además `stop`+`up` recompila sin comprobar huella y abre ~8–10 SSH secuenciales. Hecho cuando: (1) `precompilar` y `construirFront` se salten por huella si el binario/dist ya están al día (`up` sin cambios <10 s) con progreso y registro en `motores.log`; (2) `precompilar` frío desborde a Colab 8 vCPU devolviendo el binario a `~/taller/_bin` (previa comprobación glibc en Fase 0) y use `CARGO_INCREMENTAL=0` con `sccache` en la 66; (3) la preparación ligera se agrupe en menos SSH y `front` solape con `precompilar`, coordinado con `SG-56`/`SG-60`. · prioridad: alta · urgencia: alta Avance 2026-12-23 (retomado tras parar los agentes): Fases 1-3 implementadas y commiteadas, batería filtrada, suite completa y `sentinela check` en verde; pendiente Fase 4 (`sentinela app` al pool y docs) y el DoD en vivo en WANDORI-OS.

- [ ] `SG-64` — **Blindaje de cola, `self-install` y concurrencia entre agentes ($0).** Plan en `Agente/planes/plan-blindaje-cola-y-self-install-2026-12-23.md`. Evidencia (2026-12-23 03:42): `sentinela self-install` tardó >20 min porque commits solo de docs invalidaron el artefacto de 7 s (`headSha != HEAD`), esperó 1040 s detrás de `WANDORI-OS` (que murió por timeout 1200 s) compilando un árbol sucio editado a la vez por otro agente, y `ldd`/`nproc`/`tmux ls` quedaron 8–13 min en `cm-heavy`. Hecho cuando: (1) `self-install` rechace árbol sucio en <2 s, compare `headSha` contra el último commit de código (`crates/`/`Cargo.*`) para reutilizar artefactos tras commits de docs, y falle rápido/avise si `cm-heavy` está ocupado; (2) `LECTURA`/`es_ligero` incluya `ldd`, `nproc`, `uname`, `uptime`, `which`, `realpath`, `readlink`, `tmux ls/has-session` y `sentinela --version/reglas` (<3 s con cola ocupada); (3) `AGENTS.md` fije 1 agente por repo y prohíba `| Select-Object -Last N` sobre `up`/`self-install`, con pruebas y `docs-sync`. · prioridad: alta · urgencia: normal

- [ ] `SG-65` — **Flota caliente sin esperas (hasta 60 % de la 66 en caché y gestión de RAM de proyectos abiertos, $0).** Plan maestro en `Agente/planes/plan-flota-caliente-sin-esperas-2026-12-23.md`. Decidido por la usuaria (2026-12-23): priorizar velocidad al cambiar entre sus 18 proyectos usando hasta ~170 GB (60 % de los 290 GB de la 66) en cachés, dejando >=80–100 GB libres para Coolify, y gestionar la RAM de proyectos levantados (`build`, `--dev`, permanentes y con/sin BD). Hecho cuando: (1) `CARGO_PROFILE_DEV_DEBUG=line-tables-only` + `ld.lld` apliquen de forma uniforme en 66 (`cargo`/`test`/`up`) y Colab, `sccache` suba a 80 GB, `npm` use `~/.local/share/npm-cache` y `cm-sweep` proteja `<proy>_main` activo si libre >=60 GB; (2) exista `sentinela precalentar [proyecto|--todos]` con cron ocioso nocturno que deje listos `_bin`, `target` y `dist` sin competir con trabajo interactivo; (3) se alineen versiones base de los 7 `glory-template` para multiplicar hits de `sccache`; (4) `vigilar` apague `--dev` no permanentes ociosos respetando `permanente = true`, `status` muestre RAM por proyecto, `CM_HEAVY_MIN_MB` baje a ~2560–3072 MB y el pool BD del taller acote conexiones; (5) se cierre la cadena `SG-66`/`SG-53`/`SG-63`/`SG-64`/`nextest` con tiempos medidos en 4 proyectos (<10 s sin cambios, <25 s front, <30 s editando Rust). · prioridad: alta · urgencia: alta

- [ ] `SG-66` — **P0 Windows: el túnel SSH de `sentinela up` hereda los handles del pipe de `pwsh`/`tools.shell` y congela al agente hasta el timeout (30–40 min) aunque `up` ya terminó.** Evidencia en vivo (2026-12-23 04:40–05:10): `pwsh.exe` PID `29928` lanzó `sentinela up "WANDORI-OS" --sin-bd 2>&1 | Select-Object -Last 26` a las `04:40:15`; `glory-backend` terminó a las `04:41:39` (64 s), `sentinela.exe` (PID `14764`) abrió el túnel `ssh.exe` PID `27836` a las `04:41:49` y **salió**, pero `pwsh.exe` PID `29928` quedó colgado 29+ min esperando EOF porque `tunel::abrir` (`sistema/tunel.rs:104-111`) hace `Command::spawn()` en Windows con herencia de handles por defecto (`bInheritHandles=TRUE`) y sin flags de desacople (`CREATE_NEW_PROCESS_GROUP | DETACHED_PROCESS | CREATE_NO_WINDOW`). Hecho cuando en Windows `tunel::abrir` impida que `ssh.exe` herede los handles de `stdin`/`stdout`/`stderr` del padre (`SetHandleInformation(..., HANDLE_FLAG_INHERIT, 0)` o `PROC_THREAD_ATTRIBUTE_HANDLE_LIST`) y lo lance desacoplado (`creation_flags`), y una prueba real de `sentinela up "<id>" --sin-bd 2>&1 | Select-Object -Last 10` regrese en segundos tras levantar el túnel vivo. · prioridad: critica · urgencia: alta



## Bloqueos

- La VPS 89 está fuera de servicio desde el 2026-12-14; el taller vive en la principal (66).
  No se reabre sin decisión de la usuaria.
- El respaldo de datos de la 89 no se puede hacer (fuera de servicio).

## Planes activos

- `Agente/planes/plan-acelerar-up-y-taller-2026-12-23.md` — `SG-63` — acelerar `sentinela up` (skip por huella, progreso, `precompilar` frío en Colab, menos SSH) y descongestionar el ciclo de pruebas del taller ($0).
- `Agente/planes/plan-blindaje-cola-y-self-install-2026-12-23.md` — `SG-64` — blindar `self-install` (árbol limpio, commit de código, fail-fast), ampliar `LECTURA` y evitar colisiones/comandos mudos entre agentes ($0).
- `Agente/planes/plan-flota-caliente-sin-esperas-2026-12-23.md` — `SG-65` — plan maestro de flota caliente (hasta 60 % de la 66 en caché, `CARGO_PROFILE_DEV_DEBUG`, `sentinela precalentar`, alineación `glory-template` y cierre sin esperas, $0).

