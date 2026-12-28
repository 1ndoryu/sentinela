# sentinela

**Gate de calidad, guardia de comandos y mando del taller en un solo binario Rust.**

`sentinela` analiza el código con reglas léxicas, protege al agente de comandos destructivos y opera el taller donde se compila y se prueba de verdad: una VPS caliente, una sesión de RAM en el portátil y un pool efímero de Colab Pro, Freestyle e Instabox. Un binario, sin servicios externos para el perfil público, con licencia `MIT OR Apache-2.0`.

- **Gate anti-slop:** reglas con ejemplos (`sentinela explicar`), excepciones motivadas con dueño y caducidad, y sello verde por huella del cambio.
- **Guardia:** intercepta `git reset --hard`, `ssh` directo, compilaciones pesadas locales y herramientas legacy antes de que se ejecuten; el escape humano queda auditado.
- **Taller:** `sentinela cargo` enruta cada compilación Rust al motor más rápido disponible —RAM local, 66 caliente, Colab Pro 8 vCPU, Freestyle, Instabox— sin que el agente elija máquina.
- **Perfil público cero-config:** `check`, `reglas`, `explicar`, `problemas`, `alcance`, `guardia`, `hook`, `leer`, `privacidad` y `plugin` funcionan solo con el binario y un repositorio Git.

## Por qué existe

Un agente de IA escribe mucho código muy rápido. Sin un gate, el repositorio se llena de duplicados, código muerto, valores mágicos, `unwrap` en rutas calientes y pruebas vacías; sin una guardia, una sola orden en la shell puede borrar trabajo; y sin un taller, cada compilación Rust se pega al portátil durante minutos y quema disco. `sentinela` cubre las tres cosas con la misma herramienta:

1. **Gate:** reglas léxicas con ejemplos y fixtures, sello por huella del cambio y cierre de tarea que exige árbol limpio y sello vigente.
2. **Guardia:** evalúa un comando antes de ejecutarlo (`0` permitido, `75` bloqueado) y se instala como hook `PreToolUse` en los harnesses.
3. **Taller:** réplica Mutagen, cola pesada serializada (`cm-heavy`), flota caliente (`precalentar`) y cascada de compilación con desborde automático al pool.

## Inicio en 30 segundos

Requisitos: Rust ≥ 1.89 si compilas desde fuente, y Git.

```bash
cargo build --release -p sentinela-cli --no-default-features
./target/release/sentinela --version
./target/release/sentinela check
./target/release/sentinela reglas
./target/release/sentinela explicar archivo-enorme
./target/release/sentinela problemas
./target/release/sentinela guardia comprobar -- git reset --hard
```

Ese build compila el perfil público sin la feature `taller` (activa por defecto). Si ya tienes `sentinela` en el `PATH`, usa `sentinela` en lugar de `./target/release/sentinela`. Los comandos que necesitan el taller responden con un mensaje claro y código de salida `2` cuando el binario se compiló sin esa feature.

## Qué puedes hacer sin configuración

| Comando | Para qué |
|---|---|
| `sentinela check [--all]` | Analiza el repo (o todos los proyectos activos) y devuelve `0` si está limpio, `1` si hay hallazgos |
| `sentinela reglas` / `sentinela explicar <regla>` | Lista las reglas y explica una con ejemplos |
| `sentinela problemas [--proyecto <id>] [--todos]` | Revisa roadmap, Git, excepciones y deuda; `--todos` resume WIP >= 2 h y ramas/worktrees >= 12 h |
| `sentinela alcance` | Calcula el alcance de un cambio por `git diff` y su huella |
| `sentinela guardia comprobar -- <cmd>` | Evalúa un comando antes de ejecutarlo (`0` permitido, `75` bloqueado) |
| `sentinela guardia on\|off\|estado\|modo <aviso\|bloqueo>` | Activa, desactiva o consulta la guardia local |
| `sentinela guardia instalar-<harness>` | Instala el hook `PreToolUse` en Claude Code, Codex, OpenCode o Antigravity |
| `sentinela hook install` / `--global` | Instala el hook `pre-push` que exige sello verde |
| `sentinela leer <archivo> --tail N` | Lee las últimas líneas sin volcar archivos grandes al contexto |
| `sentinela privacidad --staged` | Comprueba que lo preparado para commit no lleva datos personales |
| `sentinela plugin [<nombre>]` | Lista o ejecuta plugins personales declarados en `[plugins.<nombre>]` de `config.toml` |

Códigos de salida: `0` correcto, `1` hallazgos o fallo, `2` uso o configuración inválida, `75` bloqueo deliberado de la guardia o de la cola, `76` desborde (el enrutado ya saltó al siguiente motor).

## El taller: Rust a la velocidad del motor más rápido disponible

El taller es lo que convierte a `sentinela` en un acelerador de verdad. Vive en tres capas:

- **La 66 (VPS principal):** el taller caliente. Ahí está la réplica de cada proyecto (`~/taller/<id>`, replicada con Mutagen), el `target` caliente, `sccache` compartido entre pilas hermanas, PostgreSQL y `cm-heavy`, que serializa el trabajo pesado (un solo build a la vez, `taller.slice`).
- **`R:` local (portátil):** una sesión de RAM (ImDisk) con guardas de RAM libre y disco. Los `check`/`clippy`/`test` rápidos salen en décimas de segundo sin tocar el SSD.
- **El pool efímero:** sesiones Colab Pro CPU (8 vCPU / 50 GiB) y GPU T4 (`taller-gpu`), Freestyle e Instabox. Solo para lo que la 66 no puede o no debe: `--release`, `--ignored`, target frío, `xwin` (Windows) y lotes largos.

```mermaid
flowchart LR
    A[Portátil: edición] --> B[Alcance por git diff + huella BLAKE3]
    B --> C{¿Qué toca?}
    C -->|lectura pura| D[66 sin cm-heavy]
    C -->|check/test| E[cm-heavy en la 66]
    C -->|frío o release| F[Pool: Colab → Freestyle → Instabox]
    F -->|binario validado| E
    E --> G[Sello verde]
    G --> H[sentinela close]
```

### La cascada de compilación

`sentinela cargo <args>` nunca pregunta en qué máquina compilar: lo decide solo, en este orden:

1. **`R:` local** — RAM del portátil, con guarda de RAM libre (5 GB) y disco; para `check`/`clippy`/`test` rápidos.
2. **66 caliente** — bajo `cm-heavy`; sin cuota; es donde se firma el sello.
3. **Colab Pro CPU** — 8 vCPU / 50 GiB; `--release`, `--ignored`, target frío y `xwin`.
4. **Freestyle** e **Instabox** — desborde gratuito si 66 y Colab no están disponibles.
5. **Cola de la 66** — si todo está ocupado, `exit 76` desborda al siguiente motor; `exit 75` es bloqueo deliberado (reencola tal cual, no busques vía paralela).

| Motor | Cuándo entra | Por qué |
|---|---|---|
| `R:` local | `check`/`clippy`/`test` rápidos | RAM, sin SSD, latencia de décimas de segundo |
| 66 caliente | Todo lo demás por defecto | `target` caliente, `sccache`, sin cuota, firma el sello |
| Colab Pro CPU | `--release`, `--ignored`, target frío, `xwin` | 8 vCPU / 50 GiB; fuera de la 66 y de `cm-heavy` |
| Colab Pro GPU | `sentinela run --colab-gpu` | T4 para lotes largos; `taller-gpu`, auto-apagado 20 min |
| Freestyle / Instabox | Desborde si 66 y Colab no están | Capacidad gratuita de respaldo |
| Kaggle GPU | `sentinela kaggle` (manual) | Entrenamientos y lotes largos; nunca en cascada automática |

### Lo que hace que vuele

- **Un solo build pesado a la vez en la 66** (`cm-heavy`): sin peleas por CPU/RAM entre agentes; `sentinela cola` dice quién tiene el turno y cuánto lleva.
- **Caché caliente de verdad:** `target` en la 66, `sccache` entre proyectos hermanos y `R:` en RAM. `sentinela precalentar` deja `_bin`, `target` y `dist` al día sin arrancar servicios (flota caliente, con cron nocturno opcional a las 03:17).
- **`sentinela test` por alcance:** compila y prueba solo lo que el `git diff` exige y no repite lo que ya está verde; `--completa --motivo` solo cuando toca la suite entera.
- **`sentinela run --colab -- <cmd>`:** un comando pesado puntual en Colab Pro 8 vCPU con la réplica al día; `--colab-gpu` para la T4; `--out <archivo>` deja la salida completa en un archivo y en stdout solo el resumen (menos tokens para el agente); `--stall-s` corta una celda muda.
- **`sentinela up <id>`:** arranca o repara un proyecto y lo deja visible desde el portátil; con la huella al día salta la precompilación; `--sin-bd`, `--sin-compilar`, `--forzar-build`, `--dev`, `--build`, `--permanente`.
- **`sentinela close <id> --tarea <ID>`:** cierra la tarea solo con árbol limpio, tarea fuera del roadmap y sello vigente de la misma huella.
- **El portátil no compila:** el guard de disco es duro (no lo salta `SENTINELA_PASAR=1`): un pesado local solo puede escribir target/caché en `R:`; en `C:` se rechaza con `75` y sugiere `sentinela cargo` o `sentinela run --colab`.
- **`sentinela leer <archivo> --tail N`:** últimas líneas truncadas (4096 B por línea) en vez de volcar archivos gigantes al contexto; `--resumen` da tamaño, líneas, sha256 y extremos.
- **`--en-head`:** ejecuta en un worktree limpio de `HEAD` sin tocar el árbol sucio.
- **`cm-sweep`:** poda cachés según presupuesto (objetivo 80 GB libres, suelo 60 GB; los targets activos no caducan por edad).

### Flota caliente y operación de proyectos

| Comando | Qué hace |
|---|---|
| `sentinela precalentar [proyecto\|--todos] [--instalar-cron]` | Deja `_bin`, `target` y `dist` al día sin arrancar servicios |
| `sentinela up <id> [--bd\|--sin-bd] [--dev\|--build] [--permanente]` | Arranca o repara el proyecto y lo deja visible desde el portátil |
| `sentinela stop <id>` / `sentinela stop --ociosos` | Para sesiones y túneles; `--ociosos` baja los `--dev` sin actividad > 6 h |
| `sentinela status [id]` | Sesiones, dueños, sondas y túnel de uno o todos los proyectos |
| `sentinela logs <id>` | Últimas líneas de los logs de cada puerto |
| `sentinela open <id>` | URLs que el navegador del portátil alcanza |
| `sentinela vigilar` | Recrea las sesiones `tmux` caídas de los proyectos supervisados |
| `sentinela permanente <id>` | Lee o fija la bandera `permanente` del proyecto |
| `sentinela publicar-host <id>` | Publica un dev del taller en `<nombre>-dev.<zona>` por el túnel de Cloudflare |
| `sentinela artefactos` | Artefactos que un proyecto consume de otro y si están al día |
| `sentinela puertos` | Mapa de puertos del área: colisiones, deriva de `.env` y quién ocupa cada uno |
| `sentinela sonda` | Foto del estado en el JSON del panel (contrato v1) |
| `sentinela app <id>` | Compila el `.exe` de Windows de una app de escritorio y lo instala en el portátil |
| `sentinela bloqueo <id>` | Toma el lock local de un proyecto: quién lo tiene y espera de turno |
| `sentinela alta <id>` | Da de alta un proyecto en `[[registro.proyectos]]` (plan; escribe con `--aplicar`) |
| `sentinela ignore <id>` / `unignore <id>` | Saca o devuelve un proyecto a la lista de ignorados |

### Observabilidad del taller

| Comando | Qué enseña |
|---|---|
| `sentinela ruta` | Foto viva del pool: saldo/CU, sesiones activas y motor para cada acción (`--vivo` consulta APIs) |
| `sentinela cola` | Titular de `cm-heavy`, esperas y expiraciones |
| `sentinela doctor` | Salud del taller: config, ssh, cola, réplicas y disco |
| `sentinela uso --motores` | Runs, errores, mediana y p95 por motor; top de comandos lentos |
| `sentinela audit [--fresco] [--reglas]` | Vulnerabilidades conocidas en dependencias (RUSTSEC) y telemetría de reglas |
| `sentinela colab up\|status\|stop\|limpiar` | Sesiones Colab Pro CPU/GPU, keyring y balance de compute units |
| `sentinela ram up\|down\|status\|limpiar` | Sesión `R:` del portátil: estado, RAM libre y disco |

### Guard de disco y cuota de pesados locales

La guardia limita los comandos pesados locales (`cargo`/`rustc`, `npm` pesado, `python`/`pip`/`pytest`…) con una cuota configurable en `[guardia]` de `config.toml`:

- `cuota_activa` (por defecto `true`), `cuota_por_ventana` (`1`), `cuota_ventana_min` (`60`) y `cuota_modo` (`bloqueo`).
- El guard de disco es duro y no se desactiva por configuración ni con `SENTINELA_PASAR=1`: un pesado local solo puede escribir target/caché en `R:` (sesión montada, al menos 0,5 GB libres y 4 GB de RAM libre); `C:` y otros discos se rechazan con `75` y sugerencia de `sentinela run --colab` o `sentinela cargo`.
- Los remotos (66/Colab) no pasan por este guard local.

## Guardia: el cinturón de seguridad del agente

`sentinela guardia` intercepta en el portátil `ssh` directo, pesados locales, `git` destructivo y herramientas legacy. El escape humano es `SENTINELA_PASAR=1` y queda registrado en `guardia-bloqueos.log`.

| Harness | Instalación | Hook que ejecuta |
|---|---|---|
| Claude Code | `sentinela guardia instalar-claude` | `sentinela guardia hook-claude` en `PreToolUse` (matcher `Bash`) |
| Codex | `sentinela guardia instalar-codex` | `sentinela guardia hook-codex` en `PreToolUse` (matcher `Bash`) |
| OpenCode | `sentinela guardia instalar-opencode` | Plugin local que invoca `sentinela guardia hook-claude` |
| Antigravity | `sentinela guardia instalar-antigravity` | `sentinela guardia hook-antigravity` en `PreToolUse` |

Los cuatro adaptadores son idempotentes y no necesitan `config.toml`. La guía completa —contrato de entrada/salida, rutas de configuración, verificación y desinstalación— está en [Agente/documentacion/operacion/integracion-harnesses-externos-2026-12-26.md](Agente/documentacion/operacion/integracion-harnesses-externos-2026-12-26.md).

### Guardia en shells de login (Capy)

Capy ejecuta `tools.capy.bash` con `bash -lc`, que no lee `~/.bashrc`. Para que la guardia actúe también ahí y en cualquier shell de login:

```bash
scripts/guardia-capy.sh instalar    # añade el bloque a ~/.bash_profile y ~/bin/git
scripts/guardia-capy.sh verificar   # prueba bloqueos (75), inocuos (0) y SENTINELA_PASAR=1
scripts/guardia-capy.sh desinstalar # quita el bloque y el wrapper; deja backup
```

El wrapper `~/bin/git` es necesario porque Capy define su propio `git()` después del perfil (para la coautoría); el wrapper aplica la guardia por `PATH` sin pisar ese `git()`.

## Reglas: el gate anti-slop

- `sentinela reglas` lista las reglas con su familia y qué detectan; `sentinela explicar <regla>` explica una con ejemplos y cómo se arregla.
- **Una regla = un archivo** en `crates/sentinela-core/src/reglas/` (por debajo de ~150 líneas sin contar las pruebas; si no cabe, se parte) más fixtures `bueno.<ext>` (sin hallazgo) y `malo.<ext>` (con hallazgo) en `crates/sentinela-core/tests/fixtures/<regla>/`.
- **Excepciones motivadas:** `[[excepcion]]` en `sentinela.toml` del repo, con `ruta`, `regla`, `motivo` (≥ 15 caracteres), `duenio` y `hasta` (`YYYY-MM-DD`). Una excepción sin regla, sin dueño o sin caducidad se rechaza; las reglas de seguridad no admiten excepción.
- **`.sentinelaignore`** (sintaxis `.gitignore`) excluye carpetas ajenas o legacy; una subcarpeta con `.sentinelaignore` vacío queda ignorada entera.
- **Bases de interfaz compartidas:** `css-clase-huerfana` no marca como huérfana una clase que usan los proyectos hermanos que apuntan a la base en su propia configuración (`tsconfig.json`, `vite.config.*`, `package.json` con `"file:…"`). Se leen esos manifiestos en el padre directo de la raíz.
- **Primitivas UI por autodescubrimiento:** `ui-primitiva-cruda` y `ui-primitiva-duplicada` exigen siempre las 8 primitivas estándar (`boton`, `dialogo`, `selector`, `entrada`, `area-texto`, `casilla`, `tabla`, `menu`) fuera de su componente centralizado; sin bypass inline.
- **Sello y cierre:** `sentinela check` y `sentinela test` emiten un sello por huella del cambio; `sentinela close <id> --tarea <ID>` exige árbol limpio, tarea fuera del roadmap y sello vigente de la misma huella; el hook `pre-push` bloquea el push sin sello verde.
- **Modos de `check`:** `--all` (cero hallazgos en todo el árbol), `--todos` (barrido global en una sola sesión SSH), `--solo-nuevo` (solo bloquean hallazgos en líneas añadidas o modificadas), `--alcance <manifiesto>`, `--json`, `--en-taller`.

## Referencia de comandos

### Gate y cierre

| Comando | Para qué |
|---|---|
| `sentinela check [rutas] [--all] [--todos] [--solo-nuevo] [--json]` | Analiza el árbol y falla si hay hallazgos; `--all` exige cero en todo |
| `sentinela test [filtro] [--completa --motivo <m>] [--en-head]` | Compila y prueba en el taller solo lo que el alcance exige, sin repetir lo ya verde |
| `sentinela close <id> --tarea <ID>` | Cierra la tarea: árbol limpio, tarea fuera del roadmap y sello vigente |
| `sentinela alcance` | Calcula el alcance del cambio y deja el manifiesto (solo portátil) |
| `sentinela reglas` / `sentinela explicar <regla>` | Lista las reglas y explica una con ejemplos |
| `sentinela problemas [--proyecto <id>] [--todos] [--json]` | Problemas de protocolo: roadmap, git, excepciones, target y deuda |
| `sentinela hook install [--global]` / `verificar` | Hook `pre-push` que bloquea el push sin sello verde |

### Taller y compilación

| Comando | Para qué |
|---|---|
| `sentinela cargo <args> [--env N=v] [--prepath DIR] [--proyecto ID] [--en-head]` | Corre cargo con enrutado automático (`R:` → 66 → Colab Pro 8 vCPU → Freestyle → Instabox) |
| `sentinela run [--colab\|--colab-gpu] [--out <archivo>] [--stall-s N] -- <cmd>` | Comando pesado puntual en el taller, bajo `cm-heavy`, con la réplica al día |
| `sentinela heavy -- <cmd>` | Corre un comando bajo la cola del taller (candado, techo de memoria y preflight) |
| `sentinela up <id> [--bd\|--sin-bd] [--dev\|--build] [--permanente]` | Arranca o repara un proyecto y lo deja visible desde el portátil |
| `sentinela precalentar [proyecto\|--todos] [--instalar-cron]` | Deja `_bin`, `target` y `dist` al día sin arrancar servicios |
| `sentinela stop <id>` / `stop --ociosos` | Para sesiones y túneles; `--ociosos` baja los `--dev` sin actividad > 6 h |
| `sentinela self-install` | Instala el binario en el taller desde la réplica (deja `.prev` para volver atrás) |
| `sentinela docs-sync` | Copia `AGENTS*.md` del área y la skill `sentinela` a la 66, verificando sha256 |
| `sentinela colab up\|status\|stop\|limpiar` | Sesiones Colab Pro CPU/GPU, keyring y balance de compute units |
| `sentinela ram up\|down\|status\|limpiar` | Sesión RAM local del portátil (`R:`) |
| `sentinela kaggle doctor\|push\|status\|output` | Kaggle GPU manual para entrenamientos y lotes largos (nunca en cascada) |
| `sentinela sweep-dev` | Barrido de limpieza del taller (siempre como `dev`, nunca como `root`) |

### Proyectos y operación

| Comando | Para qué |
|---|---|
| `sentinela status [id]` / `sentinela doctor` / `sentinela cola` | Estado real, salud del taller y titular de la cola pesada |
| `sentinela ruta [--vivo]` | Foto viva del pool, créditos/consumo y motor para cada acción |
| `sentinela uso [--motores] [--horas N]` | Suites completas pedidas y telemetría unificada por motor |
| `sentinela logs <id>` / `sentinela open <id>` | Últimas líneas de los logs y URLs alcanzables desde el portátil |
| `sentinela vigilar` / `sentinela permanente <id>` / `sentinela sonda` | Recrea sesiones caídas, bandera `permanente` y JSON del panel |
| `sentinela publicar-host <id>` | Publica un dev del taller por el túnel de Cloudflare |
| `sentinela artefactos` / `sentinela puertos` | Artefactos entre proyectos y mapa de puertos del área |
| `sentinela app <id>` | Compila el `.exe` de Windows de una app de escritorio y lo instala en el portátil |
| `sentinela bloqueo <id>` / `sentinela alta <id>` / `sentinela ignore <id>` | Lock local, alta en el registro e ignorar proyectos |
| `sentinela audit [--fresco] [--reglas] [--json]` | Vulnerabilidades conocidas en dependencias y telemetría de reglas |
| `sentinela config doctor\|migrar` / `sentinela taller cambiar-host` | Valida o genera `config.toml`; cambia el host del taller y sus sesiones Mutagen |

### Guardia, privacidad y utilidades

| Comando | Para qué |
|---|---|
| `sentinela guardia on\|off\|estado\|modo <aviso\|bloqueo>` | Enciende, apaga o consulta el guard global de comandos pesados |
| `sentinela guardia comprobar -- <cmd>` | Evalúa un comando antes de ejecutarlo (`0` permitido, `75` bloqueado) |
| `sentinela guardia instalar-claude\|codex\|opencode\|antigravity` | Instala el hook `PreToolUse` en el harness |
| `sentinela privacidad [--staged\|--todo\|--historial]` | Busca datos personales en lo que se va a comitear, en el árbol o en el historial |
| `sentinela leer <archivo> [--tail N] [--resumen] [--completo] [--max-linea N]` | Lector seguro de archivos grandes: últimas N líneas truncadas |
| `sentinela plugin [<nombre>] [args...]` | Lista o ejecuta plugins personales declarados en `[plugins.<nombre>]` |

## Plugins personales

Declara herramientas propias en `[plugins.<nombre>]` de `~/.config/sentinela/config.toml`. Cada plugin declara `comando` (lista argv, sin shell), `directorio` opcional y `descripcion` opcional:

```toml
[plugins.mi-plugin]
comando = ["node", "herramientas/plugin.mjs"]
directorio = "/ruta/a/mi-plugin"
descripcion = "Validador personal"
```

`sentinela plugin` lista los plugins configurados; `sentinela plugin <nombre> [args...]` ejecuta el comando con esos argumentos y devuelve su código de salida. El núcleo no conoce ningún plugin concreto.

## Configuración y variables

No hace falta `config.toml` para los comandos del perfil público. El taller usa `~/.config/sentinela/config.toml` (permisos `0600`, nunca en el repo); el ejemplo versionado está en `config/config.global.ejemplo.toml`, `sentinela config migrar` lo genera desde el taller y `sentinela config doctor` valida las claves. Secciones principales:

- `[analisis]` — dónde corre el análisis (`taller` o `local`).
- `[taller]` — host, modo (`dedicado`/`cohospedado`), rutas remotas y credencial de la cola.
- `[disco]` — techo/suelo de caché en la 66 y mínimos de arranque.
- `[guardia]` — modo del guard (`aviso`/`bloqueo`), si está activo y la cuota de pesados locales.
- `[local_ram]` — `R:` local: activo, guardas de RAM libre y disco mínimo.
- `[overflow]` y `[[overflow.trabajadores]]` — pool efímero: sesiones, timeouts, descubrimiento; `tipo = "colab-gpu"` con `gpu = "T4"` crea `taller-gpu` (auto-apagado 20 min) y solo se usa con `run --colab-gpu`.
- `[sync]` — binario de Mutagen y exclusiones por proyecto (`.sentinelaignore`).
- `[bd]` — conexión PostgreSQL del taller (solo la principal; por proyecto, su `.env`).
- `[registro]` y `[proyectos.<id>]` — proyectos activos/ignorados/legacy, puertos, `permanente`.
- `[dev_publico]` — Cloudflare Tunnel + Access para ver la UI sin túnel SSH.
- `[plugins.<nombre>]` — plugins personales.

Variables de entorno útiles:

- `SENTINELA_CONFIG` — ruta alternativa de configuración (opcional).
- `SENTINELA_AREA` — raíz del área de trabajo cuando no se infiere.
- `SENTINELA_PASAR=1` — escape humano de la guardia (auditado).
- `SENTINELA_ESTADO` — directorio de estado local.
- `SENTINELA_USO_LOG` — ruta del log de uso/motores.
- `SENTINELA_BIN` — binario a invocar en reinstalaciones.
- `CM_HEAVY_*` — mínimos de RAM/disco, espera y techo de memoria de la cola (`CM_HEAVY_MIN_MB`, `CM_HEAVY_TIMEOUT_S`, `CM_HEAVY_MIN_DISK_GB`, `CM_HEAVY_ESPERA`…).
- `MUTAGEN` — binario de Mutagen si no está en el `PATH`.

## Logs y telemetría

- `~/.local/share/sentinela/motores.log` — duración y motor de cada etapa pesada (la verdad de los tiempos está aquí, no en la shell del agente).
- `uso.log` — uso de comandos; `esperas.log` — esperas en `cm-heavy` (titular, ventana, expiraciones).
- `overflow.log` / `overflow-estado.tsv` / `creditos.tsv` — desbordes al pool, estado y créditos.
- `guardia-bloqueos.log` — cada bloqueo de la guardia (fecha y motivo, sin el comando).
- `taller-vigilante.log` (66) — pasadas del vigilante y sesiones `--dev` ociosas apagadas.
- Lectura: `sentinela uso --motores`, `sentinela cola`, `sentinela ruta`, `sentinela doctor`.

## Arquitectura

Un solo binario Rust (`sentinela`) en un workspace de seis crates:

| Crate | Papel |
|---|---|
| `sentinela-core` | Reglas léxicas, excepciones, hallazgos y guardia portátil. **Sin dependencias externas**, `MIT OR Apache-2.0`, embebible en otros harnesses |
| `sentinela-alcance` | Alcance por `git diff`, huella BLAKE3 y manifiesto del cambio |
| `sentinela-base` | Configuración, salud, problemas de protocolo y utilidades compartidas |
| `sentinela-infra` | Transporte, SSH, Mutagen, pool y protección de disco |
| `sentinela-taller` | Mando del taller: `cargo` enrutado, `cm-heavy`, `up`/`stop`, flota caliente, cierre y sello |
| `sentinela-cli` | El binario `sentinela`: subcomandos, hooks y guardia |

La feature `taller` (activa por defecto) añade los comandos de mando; `--no-default-features` compila el perfil público, que conserva `check`, `reglas`, `explicar`, `problemas`, `alcance`, `guardia`, `hook`, `leer`, `privacidad` y `plugin`. `sentinela-core` y `sentinela-alcance` no tienen ningún hardcodeo de máquina ni de proyecto: todo lo del taller vive en `sentinela-taller`, `sentinela-infra` y `sentinela-cli`.

## Como biblioteca

`sentinela-core` es un crate Rust `MIT OR Apache-2.0` sin dependencias externas. Puedes vendorizarlo en tu repo para usar las reglas y la guardia portátil desde tu propio harness: [consumo de `sentinela-core`](Agente/documentacion/operacion/consumo-sentinela-core-2026-12-26.md).

## Desarrollo

- Ver `CONTRIBUTING-AGENTES.md`: edita en el portátil, compila solo con `sentinela cargo`, una regla por archivo con fixtures `bueno.*`/`malo.*`, `sentinela check --all` en 0 antes de cada commit, commits pequeños por bloque en `main` (nada de `git add .`).
- Nunca `cargo` directo: **compilar** es `sentinela cargo check|clippy|test`; `node scripts/build-release.mjs` compila Linux + `sentinela.exe` (`cargo xwin`) y `run-cargo.mjs` es solo un shim que delega en `sentinela cargo`.
- `unwrap`, `expect`, `panic!`, `todo!()` y `dbg!` están denegados por el workspace: en producción se devuelve error; en tests se usa `assert!` o se anota `#[allow]` local con motivo.
- Estado y roadmap: `roadmap.md`; bitácora del bucle: `Agente/documentacion/bucle-sentinela-2026-12-25.md`; manual interno del taller: `Agente/documentacion/operacion/README-taller.md`.

## Licencia

`MIT OR Apache-2.0`.
