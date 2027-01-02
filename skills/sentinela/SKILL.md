---
name: sentinela
description: "Operar sentinela: gate de calidad (check/reglas/explicar/problemas/alcance/close), guardia de comandos (guardia/hook) y taller opcional de compilación y pruebas (cargo/test/run/up/stop/doctor/ruta/cola/uso/self-install/docs-sync)."
argument-hint: "sentinela <subcomando>"
---

# sentinela

[English](SKILL.en.md)

`sentinela` es un binario Rust único con tres funciones: **gate de calidad** (reglas léxicas, excepciones motivadas, sello por huella y cierre de tarea), **guardia de comandos** (evalúa una orden antes de ejecutarla y devuelve `0` permitido o `75` bloqueado) y **mando de un taller de compilación y pruebas** (capa opcional `taller`, activa por defecto).

- **Perfil público cero-config:** `check`, `reglas`, `explicar`, `problemas`, `alcance`, `guardia`, `hook`, `leer`, `privacidad` y `plugin` funcionan solo con el binario y un repositorio Git; no leen `config.toml`.
- **Capa `taller`:** añade `cargo`, `test`, `run`, `up`, `stop`, `status`, `logs`, `open`, `precalentar`, `doctor`, `ruta`, `cola`, `uso`, `colab`, `ram`, `kaggle`, `self-install`, `docs-sync`, `heavy`, `sweep-dev`, etc. Se configura en `~/.config/sentinela/config.toml` (`0600`); el ejemplo versionado es `config/config.global.ejemplo.toml`.
- **Sin taller:** compila con `--no-default-features`; los comandos de taller responden con un mensaje claro y código `2`.

## Reglas

- Ejecuta desde el checkout del proyecto; nunca con un árbol suelto.
- **No compiles a mano** cuando el taller está configurado: usa `sentinela cargo <args>` (enruta solo entre los motores configurados) y `sentinela test` para el sello; el enrutado imprime `[sentinela -> …]` con el motor elegido.
- **Salidas grandes:** no vuelques binarios/base64 a stdout ni leas archivos con líneas de MB con herramientas que cargan todo en memoria. Usa `sentinela leer <archivo> --tail N` (o `--resumen`: bytes, líneas, línea máxima y sha256) y captura salidas remotas con `sentinela run --out <archivo> -- <cmd>` (la salida completa va al archivo; en stdout, el resumen).
- **Códigos de salida:** `0` correcto, `1` hallazgos o fallo, `2` uso o configuración inválida, `75` bloqueo deliberado (guardia o cola), `76` desborde (el enrutado ya saltó al siguiente motor; no reencoles a mano).
- **`SENTINELA_PASAR=1`** es un escape humano de la guardia, nunca se usa inline desde un agente; queda auditado en `guardia-bypass.log`.
- `sentinela` es beta: un error o falso positivo es un defecto suyo. Corrígelo en su repo con una prueba y reinstala con `sentinela self-install`; no lo tapes con `ignore` ni vuelvas a un gate viejo.

## Gate de calidad

- `sentinela check [rutas] [--all] [--todos] [--solo-nuevo] [--json] [--sarif] [--alcance <manifiesto>] [--en-taller]`: analiza el árbol y devuelve `0` si está limpio o `1` si hay hallazgos; `--all` exige cero en todo el repo; `--solo-nuevo` solo bloquea lo añadido o modificado; `--todos` barre todos los proyectos activos; `--fix` aplica arreglos seguros (receta única) y `--fix-inseguro` también los que cambian comportamiento; `--json` añade `reemplazo` y `seguridad` cuando la regla los declara.
- `sentinela reglas` / `sentinela explicar <regla>`: lista las reglas con su familia y explica una con ejemplos y cómo se arregla.
- `sentinela reglas --para-agentes`: hoja compacta (≤3k tokens) con todas las reglas para el contexto de un agente.
- `sentinela problemas [--proyecto <id>] [--area <carpeta>] [--todos] [--json]`: problemas de protocolo (roadmap, git, excepciones, target, deuda, ramas/worktrees); separa lo bloqueante de lo informativo. Con `--area` y sin `--proyecto` audita el área (topes de `AGENTS*.md` y skills instaladas, desincronía con D9 y avisos); con `--proyecto` suma lo del proyecto.
- `sentinela alcance`: calcula el alcance de un cambio por `git diff` y su huella; `--completo`/`--completa` cuando corresponda.
- `sentinela close <id> --tarea <ID>`: cierra una tarea solo con árbol limpio, tarea fuera del roadmap y sello vigente de la misma huella.
- `sentinela hook install [--global]` / `sentinela hook verificar`: instala o verifica el hook `pre-push` que exige sello verde.
- `sentinela hook stop-claude|stop-codex|stop-opencode`: gate en el finish del harness; lee el JSON del harness por stdin y rechaza con el motivo y el comando exacto si falta sello, `check --solo-nuevo` falla o quedan invariantes de protocolo en disco (topes de roadmap/bitácora/planes, plan sin archivar, `bucle-hito`, `git-sin-push`, `AGENTS*.md`/skill sobre tope).
- `sentinela hook post-claude`: hechos de runtime tras un `Edit`/`Write` fallido (Claude Code); si la herramienta falló devuelve por stderr (exit 2) las líneas actuales numeradas alrededor del objetivo o las entradas cercanas del directorio si falta la ruta (≤2 KiB); sin fallo sale `0`.

### Reglas y excepciones

- Una regla = un archivo en `crates/sentinela-core/src/reglas/` más fixtures `bueno.<ext>` y `malo.<ext>` en `crates/sentinela-core/tests/fixtures/<regla>/`.
- Excepciones motivadas en `sentinela.toml` del repo: `[[excepcion]]` con `ruta`, `regla`, `motivo`, `duenio` y `hasta` (`YYYY-MM-DD`). Sin regla, dueño o caducidad se rechaza; las reglas de seguridad no admiten excepción.
- `.sentinelaignore` (sintaxis `.gitignore`) excluye carpetas ajenas o legacy; una subcarpeta con `.sentinelaignore` vacío queda ignorada entera.
- Topes de `.md`: roadmap ≤ 22.000 caracteres; planes y documentación ≤ 18.000 (`md-largo`). Un histórico que los supere necesita excepción motivada en `sentinela.toml`. Los `AGENTS*.md` del área y las skills instaladas tienen su tope en `[protocolo]` (18.000 por defecto, aviso a 15.000) y techos motivados por archivo o skill en `[protocolo.excepciones]` (un techo solo impide crecer, nunca sube el tope).
- `carpeta-agente`: avisa si `Agente/` está rastreado en Git (documentación local del protocolo que no se publica). Ignorado localmente no marca; un repo privado que lo rastree registra una excepción motivada en `sentinela.toml`, y `sentinela close` bloquea si el diff toca `Agente/`.

## Guardia

- `sentinela guardia on|off|estado` y `sentinela guardia modo aviso|bloqueo`: enciende, apaga, consulta o cambia el modo del guard global.
- `sentinela guardia comprobar -- <cmd>`: evalúa una orden antes de ejecutarla (`0` permitido, `75` bloqueado) e imprime una sugerencia accionable.
- `sentinela guardia explicar "<cmd>" [--json]` / `guardia logs [--n N] [--json]`: qué regla decide (acción, intención, motivo, sugerencia) y bloqueos/escapes por motivo.
- **Política del proyecto:** `sentinela.policy.json` en la raíz (o padre) solo aprieta la guardia con `{"bloquear":[{"patron","motivo","sugerencia"}]}` (subcadena sin mayúsculas; otra clave es error); el agente no lo edita: nombrarlo sin lectura pura se bloquea (`guardia-politica-protegida`).
- En modo `bloqueo` intercepta `ssh`/`scp`/`sftp` directos, pesados locales (`cargo`, `rustc`, `pip`, `pytest`, `python -m`/`python -c`, `npm run`, `npx -y`, `vite`, `bun`, `deno`…; `python script.py` pasa como `node script.js`), `docker`/`pkill`, `git` destructivo (`push --force`/`-f` y `--force-with-lease` sin SHA esperado —con `<ref>:<sha>` de 40 hex sí pasa—, `reset --hard`, `clean -fd`, `add .`, `restore .`, `stash`, `branch -D`, `rebase -i`), la lectura de secretos (`.env` y variantes salvo plantillas `.env.example`/`.env.sample`/`.env.template`, `~/.ssh/id_*`, credenciales como `~/.aws/credentials` o `.npmrc`; el mensaje pide pasar a la persona la ruta exacta) y herramientas legacy; sugiere `sentinela cargo test <filtro>` diario.
- **Cuota y disco:** la cuota de pesados locales se ajusta en `[guardia]` (`cuota_activa`, `cuota_por_ventana`, `cuota_ventana_min`, `cuota_modo`). El guard de disco es duro y no lo salta `SENTINELA_PASAR=1`: un pesado local solo puede escribir target/caché en la sesión de RAM local (montada, con espacio y RAM libre suficientes); en otro disco se rechaza con `75`. Los motores remotos no pasan por el guard local.
- **Hooks por harness:** `sentinela guardia instalar-claude|instalar-codex|instalar-opencode|instalar-antigravity` instala el hook `PreToolUse` correspondiente (y en Claude Code y Codex añade `hooks.Stop` con `sentinela hook stop-claude`/`stop-codex`; Claude Code recibe además `hooks.PostToolUse`/`PostToolUseFailure` con `sentinela hook post-claude`; el plugin de OpenCode lo engancha en `experimental.idle`); `sentinela guardia hook-claude` (y variantes) es el hook que evalúa la orden. Los adaptadores son idempotentes y no necesitan `config.toml`. En Capy, `capy-plugin/` (hooks `beforeTool` → `sentinela guardia hook-claude`) se añade desde la página de revisión de `tools.plugin.save`.
- `sentinela guardia verificar`: compara los hooks instalados (git, OpenCode, Claude/Codex/Antigravity) con lo que escribiría este binario (`OK`, `DESACTUALIZADA` o `no instalada`; `1` si alguna lo está). `sentinela self-install` refresca las piezas ya instaladas y `sentinela doctor` añade la comprobación `guardianes`.
- **Shells de login:** `scripts/guardia-capy.sh instalar|verificar|desinstalar` añade el bloque a `~/.bash_profile` y el wrapper `~/bin/git`; `scripts/guardia.ps1` hace el mismo intercepto en PowerShell.
- `guardia-bloqueos.log` registra cada bloqueo (fecha y motivo, sin el comando); `guardia-bypass.log` registra cada uso de `SENTINELA_PASAR=1`.

## Taller (capa opcional)

El taller es la capa que convierte el binario en un acelerador de compilación y pruebas. Se configura en `~/.config/sentinela/config.toml`; `sentinela config doctor` valida las claves y `sentinela config migrar` genera la config desde el taller.

### Enrutado de compilación

`sentinela cargo <args>` no pregunta en qué máquina compilar: lo decide solo, en orden, entre los motores configurados:

1. **RAM local** (opcional) — sesión de disco en RAM para `check`/`clippy`/`test` rápidos.
2. **Máquina caliente del taller** — bajo la cola pesada; es donde se firma el sello.
3. **Pool efímero de CPU** — `--release`, `--ignored`, target frío y compilación cruzada.
4. **Pool de respaldo** — si el taller y el pool principal no están disponibles.
5. **Cola del taller** — si todo está ocupado, `exit 76` desborda al siguiente motor; `exit 75` es bloqueo deliberado (reencola tal cual, no busques vía paralela).

- `sentinela cargo [--proyecto <id>] [--env=K=V] [--prepath=<dir>] [--en-head] <args de cargo…>`: enruta solo e imprime `[sentinela -> …]`; registra en `motores.log`; si `--release` (o `--profile release`) detecta `lto = "fat"` en `[profile.release]` y existe `[profile.release-rapido]`, avisa y sugiere `--profile release-rapido` (~7 min de LTO en Colab). `--env=K=V` se exporta también en la celda de Colab y, si la ficha declara `[build].distFront`, esa carpeta viaja en capa aparte (`/content/dist-<id>.tar.gz`, SG-208).
- `sentinela test [--proyecto <id>] [--completa --motivo <m>] [--en-head] [FILTRO]`: compila y prueba solo lo que el alcance exige, sin repetir lo ya verde; el sello se firma en el taller. Con `FILTRO` y sin `--completa` corre solo las etapas acotadas (`cargo check --tests` + `cargo test -p <crates> <filtro>`), sin clippy ni suite completa.
- `sentinela run [--out <archivo>] [--stall-s N] [--espera-s N] [--colab] [--colab-gpu] [--traer REMOTO:LOCAL] -- <cmd>`: comando pesado puntual en el taller con la réplica al día; `--out` deja la salida completa en un archivo y el resumen en stdout; `--stall-s` corta una ejecución muda; `--espera-s` fija la espera máxima por un slot Colab (300 s por defecto); `--colab --solo-subir` deja el proyecto (y hermanas) en la sesión sin ejecutar; `--colab --traer REMOTO:LOCAL` (repetible, ruta absoluta de la VM) baja archivos al terminar el comando en trozos base64 de 1 MiB verificando tamaño y sha256 (un fallo devuelve error); en `--colab` el comando comparte `CARGO_TARGET_DIR=/content/target/<proyecto>` con `sentinela cargo` (`PATH` con `release-rapido`/`release`), así que un binario de uno se reutiliza en la misma sesión; un `.sh` con `cargo` directo no se bloquea en `--colab` (sí en la 66) pero avisa de que no hereda `--profile release-rapido`; sin hueco Colab `--colab` cae a una caja (`freestyle-1`/`instabox-1` por prioridad) reescribiendo las rutas `/content/...` a las de la caja (`--colab-gpu` y `--solo-subir` no caen).
- `sentinela heavy -- <cmd>`: corre un comando bajo la cola pesada del taller (candado, techo de memoria y preflight).
- `sentinela cola`: foto de la cola pesada (titular, esperas y expiraciones). No hagas bucles de espera con `sleep` + `cola`: lanza el pesado, sigue con trabajo no pesado y mira la cola una sola vez al volver. `--liberar <PID>` suelta el turno huérfano (mata al titular y su árbol; PID de `cola`).
- `sentinela ruta [proyecto] [--vivo]` / `sentinela uso [--motores] [--horas N]`: orden del pool, uso, créditos/consumo, tiempos mediana/p95 y top de comandos lentos.
- `sentinela doctor [id]`: salud del taller (config, host, cola, réplicas y disco).

### Proyectos y operación

- `sentinela up <id> [--bd|--sin-bd] [--dev|--build] [--permanente]` / `sentinela stop <id>` / `sentinela stop --ociosos`: arranca, repara o para un proyecto y lo deja visible desde el portátil.
- `sentinela status [id]`, `sentinela logs <id>`, `sentinela open <id>`: estado real, últimas líneas de logs y URLs alcanzables.
- `sentinela precalentar [proyecto|--todos] [--instalar-cron]`: deja binarios, `target` y front al día sin arrancar servicios.
- `sentinela vigilar`, `sentinela permanente <id> [true|false]`, `sentinela sonda`: recrea sesiones caídas, bandera `permanente` y JSON del panel.
- `sentinela publicar-host <id>`, `sentinela artefactos`, `sentinela puertos`, `sentinela app <id>`, `sentinela bloqueo <id>`, `sentinela alta <id>`, `sentinela ignore <id>` / `unignore <id>`: publicación por túnel, artefactos entre proyectos, mapa de puertos, `.exe` de Windows, lock local, alta en el registro e ignorados.
- `sentinela self-install`: instala el binario en el taller desde la réplica (deja `.prev`; exige árbol limpio y commit de código; sha256 verificado).
- `sentinela docs-sync [--verificar]`: copia `AGENTS*.md` del área y las skills instaladas al taller, con sha256 verificado por archivo; bloquea con `1` si algún archivo supera su tope y `--verificar` solo comprueba. Si `[respaldo_docs] activo = true`, encadena `respaldo-docs --solo-protocolo`.
- `sentinela respaldo-docs [--solo-protocolo] [--proyecto <id>] [--sin-push] [--dry-run]`: versiona en repos privados de GitHub (`[respaldo_docs]`: `activo`, `repo_protocolo`, `repo_agentes`, `dir_espejo`) los `AGENTS*.md`/skills y, por proyecto, `roadmap.md` + `Agente/{documentacion/bucle-*.md, planes/*.md, lecciones/*.md, prevencion/*.md}`. Compara por SHA-256 contra un clon espejo local, commitea `chore(respaldo): <archivo> (±N chars)` con identidad `sentinela` y empuja fast-forward (sin red conserva el commit local y avisa); el filtro de privacidad bloquea secretos y términos privados; `close` lo llama por proyecto (push con timeout de 2 s).

### Pool efímero y GPU

- `sentinela colab up|status|stop|limpiar`: sesiones del pool efímero (CPU/GPU) y su saldo; `limpiar` libera asignaciones huérfanas.
- `sentinela ram up|down|status|limpiar`: sesión de RAM local del portátil.
- `sentinela kaggle doctor|push|status|output`: **motor GPU manual** para entrenamientos o lotes largos; nunca entra en la cascada automática de `cargo`/`test`. Requiere `[kaggle] activo = true` en `config.toml` y un token en `~/.kaggle/access_token` (nunca se imprime). `push` crea un kernel privado (GPU por defecto; `--cpu`, `--sin-internet`, `--esperar-gpu` espera hasta 5 min a que asigne GPU), `status` consulta puntual y `output` descarga con SHA-256 opcional.

## Configuración

No hace falta `config.toml` para el perfil público. El taller usa `~/.config/sentinela/config.toml` (permisos `0600`, nunca en el repo); el ejemplo versionado es `config/config.global.ejemplo.toml`. Secciones principales: `[analisis]`, `[taller]`, `[disco]`, `[guardia]`, `[local_ram]`, `[overflow]` y `[[overflow.trabajadores]]`, `[sync]`, `[bd]`, `[registro]`, `[dev_publico]`, `[kaggle]`, `[plugins.<nombre>]`, `[protocolo]` (topes de `AGENTS*.md`/skills, `[protocolo.excepciones]` y `[protocolo.bucle]`) y `[respaldo_docs]` (respaldo versionado).

Variables de entorno útiles: `SENTINELA_CONFIG` (ruta alternativa), `SENTINELA_AREA` (raíz del área), `SENTINELA_PASAR=1` (escape humano auditado), `SENTINELA_ESTADO` (directorio de estado), `SENTINELA_USO_LOG` (log de uso/motores), `SENTINELA_BIN` (binario a invocar en reinstalaciones).

## Logs y telemetría

- `motores.log` — duración y motor de cada etapa pesada.
- `uso.log` — uso de comandos; `esperas.log` — esperas en la cola pesada.
- `overflow.log` / `overflow-estado.tsv` / `creditos.tsv` — desbordes al pool, estado y créditos.
- `guardia-bloqueos.log` — cada bloqueo de la guardia (fecha y motivo, sin el comando); `guardia-bypass.log` — cada uso de `SENTINELA_PASAR=1`.
- `taller-vigilante.log` — pasadas del vigilante y sesiones ociosas apagadas.
- Lectura: `sentinela uso --motores`, `cola`, `ruta`, `doctor`.

## Automejora y reinstalación

1. Reproduce el fallo y anota archivo, regla y salida en `roadmap.md`.
2. Corrige en `crates/…` con su prueba (`sentinela cargo test <filtro>` o `sentinela test <filtro>`).
3. `sentinela check --all` en el repo → 0 hallazgos; commit y push a `main`.
4. Reinstala con `sentinela self-install` (árbol limpio y HEAD en `main`; binario del taller y `.exe` del portátil del mismo run verde, sha256 verificado y `.prev`; nunca copies el `.exe` a mano).
5. Verifica `sentinela --version` y el caso que fallaba.

## Rollback

Si `sentinela` falla de forma bloqueante: restaura el binario `.prev` que deja `self-install` en el taller y en el portátil, y revierte el commit de configuración o de hooks que corresponda. Registra la causa en `roadmap.md`.
