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

- [ ] `SG-78` — **Evitar que `sentinela cargo run` pesado acapare `cm-heavy` (7.688 s, 5 timeouts), sin perder ficheros en Colab.** Plan en `Agente/planes/plan-colab-stall-y-validador-config-2026-12-23.md` (matiz: no desbordar `run` en silencio porque el overflow no devuelve ficheros WAV/presets). Hecho cuando `sentinela cargo run --release`/`--profile release*` avise o bloquee sugiriendo `sentinela run --colab -- ...` y D2/skill lo documenten, con prueba unitaria. · prioridad: alta · urgencia: normal

- [ ] `SG-80` — **Túneles SSH de `sentinela up` sobreviven al cierre del shell del agente (5 derivas, `status` FAIL).** Plan en `Agente/planes/plan-colab-stall-y-validador-config-2026-12-23.md`. Evidencia (`revision-planes-y-auditoria-2026-12-23.md`): 5 túneles muertos sin stderr tras `up` desde shell; `tunel.rs:122` no incluye `CREATE_BREAKAWAY_FROM_JOB`. Hecho cuando `tunel::abrir` use breakaway (con fallback) sin romper `SG-66`, `status` sugiera `up --solo-tunel` y tras cerrar el shell el túnel siga vivo. · prioridad: alta · urgencia: alta

- [ ] `SG-81` — **Colab: `Clase::Infra` no dispara cooldown de 2 h e `instabox-1 suspended` se salta.** Plan en `Agente/planes/plan-colab-stall-y-validador-config-2026-12-23.md`. Evidencia: `overflow/mod.rs:93-97` suma `Infra` al cooldown y `:207-211` reintenta `instabox-1 suspended` (4 fallos). Hecho cuando `Infra` recree sesión y reintente 1 vez sin sumar fallo de cooldown, `apto_trabajador` salte `suspended` y `overflow.log` guarde stderr/clase, con pruebas. · prioridad: alta · urgencia: normal

- [ ] `SG-82` — **`sentinela run` con scripts remotos falla cerrado (3.395 s en la 66).** Plan en `Agente/planes/plan-colab-stall-y-validador-config-2026-12-23.md`. Evidencia: `mando/scripts.rs:96-112` hace `continue` si el script no existe en cwd local. Hecho cuando resuelva contra la carpeta del proyecto y bloquee hacia `--colab` si el script no existe localmente (o lo lea en 66 antes de permitirlo), con pruebas. · prioridad: alta · urgencia: normal

- [ ] `SG-83` — **Guardia: arreglar bloqueos circulares en `run --colab`, falsos positivos `--version` y `comprobar` (manteniendo `tsc --noEmit` ligero en la 66).** Plan en `Agente/planes/plan-colab-stall-y-validador-config-2026-12-23.md` (matiz: no desviar `tsc --noEmit` a Colab). Hecho cuando `run --colab -- npm ci`/`npx ...` den rc=0, `npm ci`/`vite build` pesados sugieran `--colab`, `tsc --noEmit` siga ligero en la 66, `cargo xwin --version`/`rustc --version 2>&1` den rc=0, `colab download` sugiera `sentinela colab status` y `guardia comprobar -- "ssh dev66 ls"` dé rc=75, con pruebas. · prioridad: media · urgencia: normal

- [ ] `SG-84` — **`self-install`: añadir `scripts/` a `commit_de_codigo` y disparar `build-exe.yml` si falta run.** Plan en `Agente/planes/plan-colab-stall-y-validador-config-2026-12-23.md`. Evidencia: `remoto.rs:246-250` omite `scripts/` (embebido con `include_str!` en `colab.rs:207` y `plugin.rs:6`) y sin run cae a 279–1353 s en 66. Hecho cuando un cambio en `scripts/` invalide artefactos previos y `self-install` dispare/use `build-exe.yml` en Sengi (~64 s), con pruebas. · prioridad: alta · urgencia: normal

- [ ] `SG-85` — **`sentinela run` acotado, `sha256sum` en `LECTURA` y `sentinela app` en `motores.log`.** Plan en `Agente/planes/plan-colab-stall-y-validador-config-2026-12-23.md` (matiz: no bloquear `rm -rf` legítimos dentro del proyecto). Hecho cuando `sha256sum` no tome `cm-heavy`, `sentinela app` registre ruta 66 en `motores.log`, y `find`/`curl|sh`/`cp` a `~/.local/bin` o `~/.config` queden bloqueados en `run`, con pruebas. · prioridad: media · urgencia: normal

- [ ] `SG-86` — **Verificar `sentinela precalentar --todos` en ≥3 proyectos sanos y comprobar cron `03:17`.** Plan en `Agente/planes/plan-colab-stall-y-validador-config-2026-12-23.md`. Hecho cuando deje filas `ok` en ≥3 proyectos, exista `precalentar.log` y `_bin` tenga ≥3 proyectos nuevos al día. · prioridad: media · urgencia: normal

- [ ] `SG-87` — **Cierre útil de revisión (`GLIBC_COLAB` viva, telemetría `ruta`/`.tunel.json`/`up` cancelado, docs/skill, `WANDORIUS` y roadmaps VST).** Plan en `Agente/planes/plan-colab-stall-y-validador-config-2026-12-23.md` (sin cosméticos de planes archivados ni `rayon`). Hecho cuando: (1) `preparar.rs` lea la glibc viva de `overflow.log` y `es_sesion_taller`/umbrales salgan de config; (2) `sentinela ruta` distinga sesiones configuradas vs activas, `.tunel.json` se actualice al adoptar un túnel vivo y un `up` cancelado deje rastro en `motores.log`; (3) `AGENTS-entornos.md:35` (80 GB/3072/`npm-cache`/`line-tables-only`), `## Contexto` de `roadmap.md` (run `51364284583`, 16 comprobaciones) y la skill `sentinela` (`precalentar`/`stop --ociosos`/`docs-sync`) estén al día con `docs-sync`; (4) `WANDORIUS` cierre `Cargo.lock`+`check` y la migración a `<Modal>`/`<Boton>` quede anotada en los roadmaps de `separador-vst`/`pulso-vst`/`granulador-vst`. · prioridad: baja · urgencia: normal

- [ ] `SG-88` — **Desbloquear `sqlx` sin Postgres en `overflow` (`cap-rust`, `PROYECTO TASKS`, `WANDORI-OS`).** Plan en `Agente/planes/plan-cero-colas-2026-12-23.md`. Evidencia (2026-12-23): `cap-rust` (`sqlite`, 0 macros `query!`, sin `.sqlx/`) quedó bloqueado al 100 % del overflow y retuvo `cm-heavy` 907 s con Colab libre; `PROYECTO TASKS` y `WANDORI-OS` (28 macros `query!`, sin `.sqlx/` en raíz) también quedan bloqueados. Hecho cuando `usa_bd()`/`overflow::apto()` solo exijan Postgres si hay feature `postgres` o `bd = true`/`basedatos`, `cap-rust` tenga `bd = false` en `config.toml`, se revise `.sqlx/` en `PROYECTO TASKS`/`WANDORI-OS` y pasen las pruebas unitarias. · prioridad: alta · urgencia: alta

- [ ] `SG-89` — **Reconocer `--test <archivo>` como test acotado en `tiene_filtro()` para desborde a Colab.** Plan en `Agente/planes/plan-cero-colas-2026-12-23.md`. Evidencia (2026-12-23): `cargo.rs:183-194` incluye `--test` en flags ignorados, bloqueando el overflow de los 8 proyectos con `test-archivo = "sentinela cargo test --test <archivo>"`. Hecho cuando `--test <nombre>` cuente como filtro válido en `tiene_filtro()` (manteniendo el candado `SG-12` para `cargo test` sin filtro ni `--test`), con pruebas unitarias. · prioridad: alta · urgencia: alta

- [ ] `SG-90` — **Desborde al pool en `sentinela test <filtro>` y etapas sin BD de `sentinela check` cuando la 66 está ocupada.** Plan en `Agente/planes/plan-cero-colas-2026-12-23.md`. Evidencia (2026-12-23): `sentinela test sg84_scripts` esperó 864 s en `cm-heavy` detrás de `cap-rust` con `colab-1`/`colab-2` ociosos porque `prueba.rs:146-159` nunca pasa por `overflow::despachar`. Hecho cuando `sentinela test <filtro>` y etapas `CargoCheck`/`TestsCrate` filtrado/`Clippy` sin BD desborden a Colab ante cola/target frío anotando el sello al volver, manteniendo pruebas con Postgres en la 66, con pruebas unitarias. · prioridad: alta · urgencia: alta

- [ ] `SG-91` — **Bajar `umbral_cola_s` (`15` → `5` s) y recuperar RAM reservada sin uso de `R:` local.** Plan en `Agente/planes/plan-cero-colas-2026-12-23.md`. Evidencia (2026-12-23): portátil de 16 GB con `0,65–1,1 GB` libres nunca alcanza la guarda `4,0 GB` de `R:` (0 % uso real mientras reserva 2 GB) y `umbral_cola_s = 15` retrasa cada salto a Colab. Hecho cuando `umbral_cola_s` quede en `5` s en `config.toml` y `local_ram` desmonte/evite retener 2 GB muertos bajo guarda insuficiente. · prioridad: media · urgencia: normal

- [ ] `SG-92` — **Añadir `cut` y `sed` en modo lectura (sin `-i`) a `LECTURA` de `sentinela run`.** Plan en `Agente/planes/plan-cero-colas-2026-12-23.md`. Evidencia (`esperas.log`, 2026-12-23): `sed -n 35,75p ...` y `bash -c 'ps ... | grep ... | cut ... | head -8'` entraron a `cm-heavy` y esperaron cola detrás de `cap-rust`. Hecho cuando ambos pasen sin `cm-heavy` manteniendo bloqueado `sed -i`, con pruebas unitarias en `lectura.rs`. · prioridad: media · urgencia: normal

## Bloqueos

- La VPS 89 está fuera de servicio desde el 2026-12-14; el taller vive en la principal (66).
  No se reabre sin decisión de la usuaria.
- El respaldo de datos de la 89 no se puede hacer (fuera de servicio).

## Planes activos

- `Agente/planes/plan-colab-stall-y-validador-config-2026-12-23.md` — `SG-76`..`SG-87` — estabilización de Colab (`SG-76`), blindaje priorizado de la auditoría (`SG-78`, `SG-80`..`SG-87` con matices corregidos) y validador automático de configs (`SG-77`).
- `Agente/planes/plan-cero-colas-2026-12-23.md` — `SG-88`..`SG-92` — cero colas con 2–3 agentes en paralelo (`66` + `colab-1` + `colab-2`): desbloqueo de `sqlx` sin Postgres, `--test <archivo>` en `tiene_filtro()`, overflow en `sentinela test <filtro>`, `umbral_cola_s = 5` / `R:` y lecturas `sed -n`/`cut`.


