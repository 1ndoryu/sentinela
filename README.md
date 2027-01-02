# sentinela

[![CI](https://github.com/1ndoryu/sentinela/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/1ndoryu/sentinela/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/1ndoryu/sentinela)](https://github.com/1ndoryu/sentinela/releases/latest)
[![License](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](LICENSE-MIT)

**Gate de calidad, guardia de comandos y mando de un taller de compilación en un solo binario Rust.** · [English](README.en.md)

`sentinela` analiza el código con reglas léxicas, protege al agente de comandos destructivos y opera un taller de compilación y pruebas: una máquina caliente con la réplica del proyecto, una sesión de RAM local opcional en el portátil y un pool de máquinas efímeras que se usa cuando hace falta más CPU o GPU. Un binario, sin servicios externos para el perfil público, con licencia `MIT OR Apache-2.0`.

- **Gate anti-slop:** reglas con ejemplos (`sentinela explicar`), excepciones motivadas con dueño y caducidad, y sello verde por huella del cambio.
- **Guardia:** intercepta `git reset --hard`, `ssh` directo, compilaciones pesadas locales y herramientas legacy antes de que se ejecuten; el escape humano queda auditado.
- **Taller:** `sentinela cargo` enruta cada compilación Rust al motor más rápido disponible —RAM local, máquina caliente del taller, pool efímero— sin que el agente elija máquina.
- **Perfil público cero-config:** `check`, `reglas`, `explicar`, `problemas`, `alcance`, `guardia`, `hook`, `leer`, `privacidad` y `plugin` funcionan solo con el binario y un repositorio Git.

## Por qué existe

Un agente de IA escribe mucho código muy rápido. Sin un gate, el repositorio se llena de duplicados, código muerto, valores mágicos, `unwrap` en rutas calientes y pruebas vacías; sin una guardia, una sola orden en la shell puede borrar trabajo; y sin un taller, cada compilación Rust se pega al portátil durante minutos y quema disco. `sentinela` cubre las tres cosas con la misma herramienta:

1. **Gate:** reglas léxicas con ejemplos y fixtures, sello por huella del cambio y cierre de tarea que exige árbol limpio y sello vigente.
2. **Guardia:** evalúa un comando antes de ejecutarlo (`0` permitido, `75` bloqueado) y se instala como hook `PreToolUse` en los harnesses.
3. **Taller:** réplica del proyecto en una máquina caliente, cola pesada serializada, flota caliente y cascada de compilación con desborde automático al pool.

## Descargar

Binarios del perfil público (sin la feature `taller`) para Linux x86_64 y Windows x86_64 en [Releases](https://github.com/1ndoryu/sentinela/releases/latest):

| Plataforma | Archivo | Verificación |
|---|---|---|
| Linux x86_64 | `sentinela-linux-x86_64.tar.gz` | `sha256sum -c sentinela-linux-x86_64.tar.gz.sha256` |
| Windows x86_64 | `sentinela-windows-x86_64.zip` | `Get-FileHash -Algorithm SHA256 sentinela-windows-x86_64.zip` |

```bash
curl -LO https://github.com/1ndoryu/sentinela/releases/latest/download/sentinela-linux-x86_64.tar.gz
curl -LO https://github.com/1ndoryu/sentinela/releases/latest/download/sentinela-linux-x86_64.tar.gz.sha256
sha256sum -c sentinela-linux-x86_64.tar.gz.sha256
tar -xzf sentinela-linux-x86_64.tar.gz
./sentinela --version
```

Cada archivo incluye el binario, `README.md` y las licencias `LICENSE-MIT` y `LICENSE-APACHE`. Para compilar desde fuente, ver [Inicio en 30 segundos](#inicio-en-30-segundos).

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
| `sentinela reglas --para-agentes` | Hoja compacta (≤3k tokens) con todas las reglas para el contexto de un agente |
| `sentinela problemas [--proyecto <id>] [--area <carpeta>] [--todos]` | Revisa roadmap, Git, excepciones y deuda; `--area` sin proyecto audita los `AGENTS*.md` del área y las skills instaladas; `--todos` resume trabajo en curso y ramas/worktrees viejos |
| `sentinela alcance` | Calcula el alcance de un cambio por `git diff` y su huella |
| `sentinela guardia comprobar -- <cmd>` | Evalúa un comando antes de ejecutarlo (`0` permitido, `75` bloqueado) |
| `sentinela guardia explicar "<cmd>" [--json]` / `guardia logs [--n N] [--json]` | Traza la regla que decide (acción, intención, motivo, sugerencia) y resume bloqueos y escapes por motivo |
| `sentinela guardia verificar` | Compara los hooks globales, el plugin de OpenCode y los hooks de Claude/Codex/Antigravity con lo que escribiría este binario (`1` si alguna está desactualizada) |
| `sentinela guardia on\|off\|estado\|modo <aviso\|bloqueo>` | Activa, desactiva o consulta la guardia local |
| `sentinela guardia instalar-<harness>` | Instala el hook `PreToolUse` en Claude Code, Codex, OpenCode o Antigravity |
| `sentinela hook install` / `--global` | Instala los hooks `pre-commit` (topes de protocolo, `Agente/`/`roadmap.md`) y `pre-push` (sello verde) |
| `sentinela hook stop-claude\|stop-codex\|stop-opencode` | Gate en el finish: rechaza con el motivo y el comando exacto si falta sello, `check --solo-nuevo` falla o quedan invariantes de protocolo (topes de roadmap/bitácora/planes, `bucle-hito`, `git-sin-push`, `AGENTS*.md`/skill sobre tope) |
| `sentinela hook post-claude` | Hechos de runtime tras un `Edit`/`Write` fallido (PostToolUse de Claude Code): líneas actuales numeradas alrededor del objetivo o entradas cercanas si falta la ruta (≤2 KiB) |
| `sentinela leer <archivo> --tail N` | Lee las últimas líneas sin volcar archivos grandes al contexto |
| `sentinela privacidad --staged` | Comprueba que lo preparado para commit no lleva datos personales |
| `sentinela plugin [<nombre>]` | Lista o ejecuta plugins personales declarados en `[plugins.<nombre>]` de `config.toml` |

Códigos de salida: `0` correcto, `1` hallazgos o fallo, `2` uso o configuración inválida, `75` bloqueo deliberado de la guardia o de la cola, `76` desborde (el enrutado ya saltó al siguiente motor).

## El taller: Rust a la velocidad del motor más rápido disponible

El taller es la capa opcional de `sentinela` (feature `taller`, activa por defecto) que convierte el binario en un acelerador de compilación y pruebas. Se configura en `~/.config/sentinela/config.toml`; `config/config.global.ejemplo.toml` trae todas las claves comentadas. Guía completa del taller: [docs/taller.md](docs/taller.md). Consta de tres piezas:

- **La máquina caliente (el taller):** una máquina remota con la réplica de cada proyecto, la caché de compilación y una cola pesada que serializa el trabajo (un solo build pesado a la vez). Es donde se firma el sello.
- **La sesión de RAM local (opcional):** un disco en RAM en el portátil, con guardas de RAM libre y espacio, para `check`/`clippy`/`test` rápidos sin tocar el SSD.
- **El pool efímero:** máquinas de CPU y GPU que se levantan bajo demanda para lo que la máquina caliente no puede o no debe hacer: `--release`, `--ignored`, target frío, compilación cruzada y lotes largos.

```mermaid
flowchart LR
    A[Portátil: edición] --> B[Alcance por git diff + huella]
    B --> C{¿Qué toca?}
    C -->|lectura pura| D[Taller sin cola]
    C -->|check/test| E[Cola pesada del taller]
    C -->|frío o release| F[Pool efímero]
    F -->|binario validado| E
    E --> G[Sello verde]
    G --> H[sentinela close]
```

### La cascada de compilación

`sentinela cargo <args>` nunca pregunta en qué máquina compilar: lo decide solo, en este orden:

1. **RAM local** — si la sesión está activa y hay RAM libre; para `check`/`clippy`/`test` rápidos.
2. **Máquina caliente del taller** — bajo la cola pesada; sin cuota; es donde se firma el sello.
3. **Pool efímero de CPU** — `--release`, `--ignored`, target frío y compilación cruzada.
4. **Pool de respaldo** — si el taller y el pool principal no están disponibles.
5. **Cola del taller** — si todo está ocupado, `exit 76` desborda al siguiente motor; `exit 75` es bloqueo deliberado (reencola tal cual, no busques vía paralela).

| Motor | Cuándo entra | Por qué |
|---|---|---|
| RAM local | `check`/`clippy`/`test` rápidos | RAM, sin SSD, latencia mínima |
| Taller (máquina caliente) | Todo lo demás por defecto | Caché caliente, sin cuota, firma el sello |
| Pool CPU | `--release`, `--ignored`, target frío, compilación cruzada | Más núcleos y memoria; fuera de la cola del taller |
| Pool GPU | Canal explícito de GPU | GPU para lotes largos |
| Pool de respaldo | Desborde si el taller y el pool principal no están | Capacidad extra |
| GPU manual | `sentinela kaggle` | Entrenamientos y lotes largos; nunca en cascada automática |

### Lo que hace que vuele

- **Un solo build pesado a la vez en el taller:** la cola pesada serializa el trabajo; `sentinela cola` dice quién tiene el turno y cuánto lleva. Si el cliente de un `sentinela run` se corta, `sentinela cola --liberar <PID>` libera el turno huérfano; un servidor va acotado con `timeout`.
- **Caché caliente de verdad:** `target` en el taller, caché de compilación compartida entre proyectos y la sesión de RAM local. `sentinela precalentar` deja los binarios, el `target` y el front al día sin arrancar servicios (flota caliente, con cron nocturno opcional).
- **`sentinela test` por alcance:** compila y prueba solo lo que el `git diff` exige y no repite lo que ya está verde; `--completa --motivo` solo cuando toca la suite entera; con filtro (`sentinela test <filtro>`) corre las etapas acotadas de `rust-rapido` (`cargo check --tests` + `cargo test -p <crates> <filtro>`), sin clippy ni suite completa aunque el alcance sea `completo` (V200).
- **`sentinela run --out <archivo> -- <cmd>`:** un comando pesado puntual en el taller con la réplica al día; la salida completa va al archivo y en stdout solo queda el resumen (menos tokens para el agente); `--stall-s` corta una ejecución muda.
- **`sentinela up <id>`:** arranca o repara un proyecto y lo deja visible desde el portátil; con la huella al día salta la precompilación; `--sin-bd`, `--sin-compilar`, `--forzar-build`, `--dev`, `--build`, `--permanente`.
- **`permanente` en `dev` y en `build`:** `sentinela up <id> --dev` o `--build` con `permanente = true` (o `--permanente`) envuelve cada sesión en el bucle de reinicio, la registra en `supervisar/` para que `vigilar` la recree, `stop --ociosos` no la apaga y el túnel usa el keepalive corto. `modo` elige el modo por defecto y el bloque `[build]` sigue disponible con `--build` aunque `modo = "dev"`.
- **`sentinela close <id> --tarea <ID>`:** cierra la tarea solo con árbol limpio, tarea fuera del roadmap y sello vigente de la misma huella.
- **El portátil no compila:** el guard de disco es duro (no lo salta `SENTINELA_PASAR=1`): un pesado local solo puede escribir target/caché en la sesión de RAM; en otro disco se rechaza con `75` y sugiere `sentinela cargo` o `sentinela run`.
- **`sentinela leer <archivo> --tail N`:** últimas líneas truncadas por línea en vez de volcar archivos gigantes al contexto; `--resumen` da tamaño, líneas, sha256 y extremos.
- **`--en-head`:** ejecuta en un worktree limpio de `HEAD` sin tocar el árbol sucio.
- **Poda de cachés por presupuesto:** el taller poda cachés viejas sin tocar los targets activos.

### Flota caliente y operación de proyectos

| Comando | Qué hace |
|---|---|
| `sentinela precalentar [proyecto\|--todos] [--instalar-cron]` | Deja binarios, `target` y front al día sin arrancar servicios |
| `sentinela up <id> [--bd\|--sin-bd] [--dev\|--build] [--permanente]` | Arranca o repara el proyecto y lo deja visible desde el portátil |
| `sentinela stop <id>` / `sentinela stop --ociosos` | Para sesiones y túneles; `--ociosos` baja los `--dev` sin actividad |
| `sentinela status [id]` | Sesiones, dueños, sondas y túnel de uno o todos los proyectos |
| `sentinela logs <id>` | Últimas líneas de los logs de cada puerto |
| `sentinela open <id>` | URLs que el navegador del portátil alcanza |
| `sentinela vigilar` | Recrea las sesiones caídas de los proyectos supervisados |
| `sentinela permanente <id>` | Lee o fija la bandera `permanente` del proyecto |
| `sentinela publicar-host <id>` | Publica un dev del taller en un subdominio por túnel |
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
| `sentinela ruta` | Foto viva del pool, saldo y motor para cada acción (`--vivo` consulta las APIs) |
| `sentinela cola` | Titular de la cola pesada, esperas y expiraciones |
| `sentinela doctor` | Salud del taller: config, ssh, cola, réplicas y disco |
| `sentinela uso --motores` | Runs, errores, mediana y p95 por motor; top de comandos lentos |
| `sentinela audit [--fresco] [--reglas]` | Vulnerabilidades conocidas en dependencias (RUSTSEC) y telemetría de reglas |
| `sentinela colab up\|status\|stop\|limpiar` | Sesiones del pool efímero, estado y saldo |
| `sentinela ram up\|down\|status\|limpiar` | Sesión de RAM local del portátil: estado, RAM libre y disco |

### Guard de disco y cuota de pesados locales

La guardia limita los comandos pesados locales (`cargo`/`rustc`, `npm` pesado, `pip`/`pytest`/`python -m`/`python -c`…; `python script.py` es ligero, como `node script.js`) con una cuota configurable en `[guardia]` de `config.toml`:

- `cuota_activa`, `cuota_por_ventana`, `cuota_ventana_min` y `cuota_modo` (`aviso` o `bloqueo`).
- El guard de disco es duro y no se desactiva por configuración ni con `SENTINELA_PASAR=1`: un pesado local solo puede escribir target/caché en la sesión de RAM (montada, con espacio y RAM libre suficientes); en otro disco se rechaza con `75` y sugiere `sentinela cargo` o `sentinela run`.
- Los motores remotos no pasan por este guard local.

## Guardia: el cinturón de seguridad del agente

`sentinela guardia` intercepta en el portátil `ssh` directo, pesados locales, `git` destructivo, lectura de archivos de secretos (`.env` y variantes, salvo plantillas `.env.example`/`.env.sample`/`.env.template`; claves `~/.ssh/id_*`; credenciales como `~/.aws/credentials`, `.npmrc`, `.netrc` o `.docker/config.json`; el mensaje pide al agente pasar a la persona la ruta exacta del archivo para que lo abra, lea o cambie ella) y herramientas legacy. El escape humano es `SENTINELA_PASAR=1` y queda registrado en `guardia-bypass.log`; los bloqueos se anotan en `guardia-bloqueos.log`.

**Política del proyecto (`sentinela.policy.json`):** un repo puede apretar la guardia con un `sentinela.policy.json` en su raíz (o en una carpeta padre, hasta la raíz del repo): `{"bloquear": [{"patron": "docker rm", "motivo": "no borrar contenedores del host", "sugerencia": "coolify-manager deploy-service"}]}`. El `patron` es una subcadena del comando sin distinguir mayúsculas; el archivo solo admite `bloquear` (cualquier otra clave, como `permitir`, es error y se avisa) y el agente no lo edita: cualquier comando que lo nombre y no sea lectura pura (`cat`, `git diff`…) se bloquea con `guardia-politica-protegida`.

**Diagnóstico de la guardia:** `sentinela guardia explicar "<comando>" [--json]` dice qué regla decide, con qué acción, intención (`hard_stop`, `use_alternative`, `scope_down` o `manual_only`), motivo y sugerencia; `sentinela guardia logs [--n N] [--json]` resume los bloqueos por motivo y los escapes humanos (`SENTINELA_PASAR=1`) con su última fecha.

| Harness | Instalación | Hook que ejecuta |
|---|---|---|
| Claude Code | `sentinela guardia instalar-claude` | `sentinela guardia hook-claude` en `PreToolUse` (matcher `Bash`) |
| Codex | `sentinela guardia instalar-codex` | `sentinela guardia hook-codex` en `PreToolUse` (matcher `Bash`) |
| OpenCode | `sentinela guardia instalar-opencode` | Plugin local que invoca `sentinela guardia hook-claude` |
| Antigravity | `sentinela guardia instalar-antigravity` | `sentinela guardia hook-antigravity` en `PreToolUse` |
| Capy | `capy-plugin/` (plugin de hooks; se guarda con `tools.plugin.save`) | `beforeTool` (matcher `bash`) → `sentinela guardia hook-claude` |

Los instaladores de Claude Code y Codex añaden además el gate en el finish (`hooks.Stop` →
`sentinela hook stop-claude` / `stop-codex`), y el plugin de OpenCode lo engancha en
`experimental.idle`: si el código no tiene sello o `check --solo-nuevo` falla, el agente recibe el
motivo y el comando exacto antes de terminar. El instalador de Claude Code añade también
`hooks.PostToolUse` y `hooks.PostToolUseFailure` con `sentinela hook post-claude`: si un edit
falla, el agente recibe las líneas actuales numeradas alrededor del objetivo (≤2 KiB) o las
entradas cercanas del directorio si falta la ruta.

Los adaptadores de Claude Code, Codex, OpenCode y Antigravity son idempotentes y no necesitan `config.toml`; el plugin de Capy se añade desde la página de revisión que devuelve `tools.plugin.save` (`/settings/mcp/add/<id>`) y no depende del binario para instalarse. `sentinela guardia verificar` revisa las piezas instaladas frente a lo que escribiría el binario y `sentinela self-install` refresca las que ya existían. La guía completa —contrato de entrada/salida, rutas de configuración, verificación y desinstalación— está en [docs/integracion-harnesses-externos.md](docs/integracion-harnesses-externos.md).

### Guardia en shells de login

Los shells de login (`bash -lc`) no leen `~/.bashrc`. Para que la guardia actúe también ahí:

```bash
scripts/guardia-capy.sh instalar    # añade el bloque a ~/.bash_profile y ~/bin/git
scripts/guardia-capy.sh verificar   # prueba bloqueos (75), inocuos (0) y SENTINELA_PASAR=1
scripts/guardia-capy.sh desinstalar # quita el bloque y el wrapper; deja backup
```

El wrapper `~/bin/git` es necesario cuando el harness define su propio `git()` después del perfil (para la coautoría); el wrapper aplica la guardia por `PATH` sin pisar ese `git()`. En PowerShell, `scripts/guardia.ps1` hace el mismo intercepto.

## Reglas: el gate anti-slop

- `sentinela reglas` lista las reglas con su familia y qué detectan; `sentinela explicar <regla>` explica una con ejemplos y cómo se arregla.
- **Una regla = un archivo** en `crates/sentinela-core/src/reglas/` más fixtures `bueno.<ext>` (sin hallazgo) y `malo.<ext>` (con hallazgo) en `crates/sentinela-core/tests/fixtures/<regla>/`.
- **Excepciones motivadas:** `[[excepcion]]` en `sentinela.toml` del repo, con `ruta`, `regla`, `motivo`, `duenio` y `hasta` (`YYYY-MM-DD`). Una excepción sin regla, sin dueño o sin caducidad se rechaza; las reglas de seguridad no admiten excepción.
- **`.sentinelaignore`** (sintaxis `.gitignore`) excluye carpetas ajenas o legacy; una subcarpeta con `.sentinelaignore` vacío queda ignorada entera.
- **Bases de interfaz compartidas:** `css-clase-huerfana` no marca como huérfana una clase que usan los proyectos hermanos que apuntan a la base en su propia configuración (`tsconfig.json`, `vite.config.*`, `package.json` con `"file:…"`). Se leen esos manifiestos en el padre directo de la raíz.
- **Primitivas UI por autodescubrimiento:** `ui-primitiva-cruda` y `ui-primitiva-duplicada` exigen siempre las 8 primitivas estándar (`boton`, `dialogo`, `selector`, `entrada`, `area-texto`, `casilla`, `tabla`, `menu`) fuera de su componente centralizado; sin bypass inline. `selector` cubre `<select>` en JSX y `createEl('select')`/`createElement('select')` en TS.
- **Inputs numéricos nativos:** `ui-input-numerico-crudo` marca `<input type="number">` y `<input type="range">` en TS/JS/HTML fuera de las primitivas (`primitivas/`, `primitives/`, `components/ui/`, `componentes/ui/`, `sistema-os/`) y recuerda usar la primitiva del proyecto (`primitivas/campo-numero.ts` o `primitivas/slider.ts`).
- **Archivos truncados:** `archivo-truncado` marca JSON que termina antes de tiempo y llaves, cadenas o comentarios abiertos en Rust, TS/JS, Python y Go (excluye `.tsx`, `.jsx`, `.css`, `.yaml`, `.yml`, `.toml` y archivos de más de 256 KiB); la receta pide reescribir el archivo completo o restaurar su última versión.
- **Python:** `sentinela-core` analiza también `.py` (comentarios `#`, cadenas triples, `def`/`class` por indentación): `error-enmascarado` (`except` que devuelve `True`/`[]`/`None`/`0` sin log ni re-raise), `error-silenciado` (`except: pass` o `…`), `except-desnudo` (`except:` sin tipo), `subprocess-shell` (`subprocess` con `shell=True`) y `comparacion-none` (`== None`/`!= None`), `codigo-incompleto` (`# TODO`), `anidacion-excesiva` (más de 4 niveles de indentación), `funcion-larga` (tope 70) y `parametros-excesivos` (9 o más); `escaneados` publica `py=`.
- **Sello y cierre:** `sentinela check` y `sentinela test` emiten un sello por huella del cambio; `sentinela close <id> --tarea <ID>` exige árbol limpio, tarea fuera del roadmap y sello vigente de la misma huella; el hook `pre-push` bloquea el push sin sello verde.
- **Topes de `.md`:** `md-largo` mide caracteres, no líneas: roadmap ≤ 22.000 y planes/documentación ≤ 18.000. Un documento histórico que los supere necesita una excepción motivada en `sentinela.toml`. `check` no los evalúa como regla: `check --all` avisa al final (y el hook `pre-commit` bloquea) si el roadmap o un `.md` vivo superan su tope; `sentinela problemas` los lista.
- **`Agente/` fuera de lo público:** `carpeta-agente` avisa si `Agente/` está rastreado en Git (la documentación local del protocolo no se publica). Ignorado localmente no marca; un repo privado que lo rastree registra una excepción motivada en `sentinela.toml`, y `sentinela close` bloquea si el diff toca `Agente/`.
- **Modos de `check`:** `--all` (cero hallazgos en todo el árbol), `--todos` (barrido global en una sola sesión remota), `--solo-nuevo` (solo bloquean hallazgos en líneas añadidas o modificadas), `--alcance <manifiesto>`, `--json`, `--sarif` (SARIF 2.1.0 para CI), `--en-taller`, `--fix` (aplica solo arreglos seguros, reglas de receta única, y vuelve a analizar) y `--fix-inseguro` (añade las recetas que pueden cambiar comportamiento; avisa y pide revisar el diff). El `--json` añade `reemplazo` (la línea corregida exacta) cuando la regla puede calcular el arreglo y `seguridad` (`"seguro"`/`"inseguro"`) cuando la regla lo declara (`comparacion-none` hoy).

## Comparativa con otras herramientas

Medición del 2027-01-02 (H203; 5 corridas en un portátil Windows de 8 CPU, máquina al 87–100 % de CPU; mediana y rango). Metodología, versiones y todas las mediciones (`H118`..`H203`) en [docs/comparativa.md](docs/comparativa.md). Donde `sentinela` gana:

- **Guardia (`C4`):** 55,0 ms (40,6–78,4) frente a 488,6 ms de `CC Safety Net` y 455,0 ms de `agent-damage-control`; la más rápida de las tres, sin solape de rangos.
- **Latencia (`C1`):** 183,2 ms (80,3–238,0) frente a 673,2 ms de `biome`, 4,8 s de `opengrep` y 17,6 s de `semgrep`; en `H203` queda por detrás de `ast-grep` (100,7 ms), `oxlint` (133,3 ms) y `ruff` (141,4 ms), con la máquina más cargada que en `H198` (76,3 ms; CPU 72–95 %).
- **Salida (`C3`):** 3 301 bytes de JSON frente a 8 029 de `ast-grep`, 4 990–5 001 de `semgrep` y 4 775 de `opengrep`; `ruff` (794), `oxlint` (694–695) y `biome` (1 083–1 086) pesan menos.
- **A/B de agente (`C5`, `glory-harness`, 6 tareas, 1 repetición):** con `deepseek-v4-flash` pasa de 3/6 a 5/6, con −35 % de tokens de prompt (1 197 546 frente a 1 848 977), 139 llamadas frente a 229 y 206,6 s frente a 294,8 s. Con `hy4-flash` el mismo binario empeora (3/6 → 2/6): el efecto depende del modelo y se publica igual.
- **Hallazgos (`C2`):** 11 en H203 (9 en H147; 11 desde las reglas añadidas en V148/V150) frente a 1–5 de las alternativas sobre el mismo corpus; cuenta hallazgos, no aciertos, así que no se presenta como precisión.

Lo que no se gana: `C1` frente a `ast-grep`, `oxlint` y `ruff` y `C3` frente a `ruff`, `oxlint` y `biome`. El corpus es pequeño y congelado y las cifras son de un portátil, no de un servidor.

## Referencia de comandos

### Gate y cierre

| Comando | Para qué |
|---|---|
| `sentinela check [rutas] [--all] [--todos] [--solo-nuevo] [--json] [--sarif] [--fix] [--fix-inseguro]` | Analiza el árbol y falla si hay hallazgos; `--all` exige cero en todo; `--sarif` sale en SARIF 2.1.0 para CI; `--fix` aplica solo arreglos seguros y `--fix-inseguro` también los que pueden cambiar comportamiento |
| `sentinela test [filtro] [--completa --motivo <m>] [--en-head]` | Compila y prueba en el taller solo lo que el alcance exige, sin repetir lo ya verde; un filtro sin `--completa` corre las etapas acotadas, sin clippy ni suite completa |
| `sentinela close <id> --tarea <ID>` | Cierra la tarea: árbol limpio, tarea fuera del roadmap y sello vigente |
| `sentinela alcance` | Calcula el alcance del cambio y deja el manifiesto (solo portátil) |
| `sentinela reglas` / `sentinela explicar <regla>` | Lista las reglas y explica una con ejemplos |
| `sentinela problemas [--proyecto <id>] [--area <carpeta>] [--todos] [--json]` | Problemas de protocolo: roadmap, git, excepciones, target, deuda; `--area` sin proyecto audita `AGENTS*.md` y skills instaladas |
| `sentinela hook install [--global]` / `verificar` | Hooks `pre-commit` (topes de protocolo y `Agente/`/`roadmap.md`) y `pre-push` (bloquea sin sello verde) |
| `sentinela hook stop-claude\|stop-codex\|stop-opencode` | Gate en el finish del harness: rechaza con el motivo y el comando exacto si falta sello o quedan invariantes de protocolo |
| `sentinela hook post-claude` | PostToolUse de Claude Code: si un edit falla, líneas actuales numeradas alrededor del objetivo o entradas cercanas si falta la ruta (≤2 KiB) |

### Taller y compilación

| Comando | Para qué |
|---|---|
| `sentinela cargo <args> [--env N=v] [--prepath DIR] [--proyecto ID] [--en-head]` | Corre cargo con enrutado automático (RAM local → taller → pool → cola) |
| `sentinela run [--out <archivo>] [--stall-s N] -- <cmd>` | Comando pesado puntual en el taller, bajo la cola pesada, con la réplica al día; las banderas de pool lo ejecutan en una máquina efímera |
| `sentinela heavy -- <cmd>` | Corre un comando bajo la cola del taller (candado, techo de memoria y preflight) |
| `sentinela up <id> [--bd\|--sin-bd] [--dev\|--build] [--permanente]` | Arranca o repara un proyecto y lo deja visible desde el portátil |
| `sentinela precalentar [proyecto\|--todos] [--instalar-cron]` | Deja binarios, `target` y front al día sin arrancar servicios |
| `sentinela stop <id>` / `stop --ociosos` | Para sesiones y túneles; `--ociosos` baja los `--dev` sin actividad |
| `sentinela self-install` | Instala el binario en el taller desde la réplica (deja `.prev` para volver atrás) |
| `sentinela docs-sync [--verificar]` | Copia `AGENTS*.md` del área y las skills instaladas al taller, verificando sha256; bloquea si alguna supera su tope (`--verificar` solo comprueba) y encadena `respaldo-docs` si `[respaldo_docs] activo` |
| `sentinela respaldo-docs [--solo-protocolo] [--proyecto <id>] [--sin-push] [--dry-run]` | Versiona `AGENTS*.md`/skills y los docs vivos de cada proyecto en repos privados de GitHub (`[respaldo_docs]`): espejo local, diff con delta de caracteres, filtro de privacidad y push fast-forward |
| `sentinela colab up\|status\|stop\|limpiar` | Sesiones del pool efímero, estado y saldo |
| `sentinela ram up\|down\|status\|limpiar` | Sesión de RAM local del portátil |
| `sentinela kaggle doctor\|push\|status\|output` | GPU manual para entrenamientos y lotes largos (nunca en cascada); `push` acepta `--cpu`, `--sin-internet` y `--esperar-gpu` (máximo 5 min) |
| `sentinela sweep-dev` | Barrido de limpieza del taller (siempre como `dev`, nunca como `root`) |

### Proyectos y operación

| Comando | Para qué |
|---|---|
| `sentinela status [id]` / `sentinela doctor` / `sentinela cola` | Estado real, salud del taller y titular de la cola pesada |
| `sentinela ruta [--vivo]` | Foto viva del pool y motor para cada acción |
| `sentinela uso [--motores] [--horas N]` | Suites completas pedidas y telemetría unificada por motor |
| `sentinela logs <id>` / `sentinela open <id>` | Últimas líneas de los logs y URLs alcanzables desde el portátil |
| `sentinela vigilar` / `sentinela permanente <id>` / `sentinela sonda` | Recrea sesiones caídas, bandera `permanente` y JSON del panel |
| `sentinela publicar-host <id>` | Publica un dev del taller por túnel |
| `sentinela artefactos` / `sentinela puertos` | Artefactos entre proyectos y mapa de puertos del área |
| `sentinela app <id>` | Compila el `.exe` de Windows de una app de escritorio y lo instala en el portátil |
| `sentinela bloqueo <id>` / `sentinela alta <id>` / `sentinela ignore <id>` | Lock local, alta en el registro e ignorar proyectos |
| `sentinela audit [--fresco] [--reglas] [--json]` | Vulnerabilidades conocidas en dependencias y telemetría de reglas |
| `sentinela config doctor\|migrar` / `sentinela taller cambiar-host` | Valida o genera `config.toml`; cambia el host del taller y sus sesiones de sincronización |

### Guardia, privacidad y utilidades

| Comando | Para qué |
|---|---|
| `sentinela guardia on\|off\|estado\|modo <aviso\|bloqueo>` | Enciende, apaga o consulta el guard global de comandos pesados |
| `sentinela guardia comprobar -- <cmd>` | Evalúa un comando antes de ejecutarlo (`0` permitido, `75` bloqueado) |
| `sentinela guardia explicar "<cmd>" [--json]` / `guardia logs [--n N] [--json]` | Traza la regla que decide (acción, intención, motivo, sugerencia) y resume bloqueos y escapes por motivo |
| `sentinela guardia verificar` | Compara los hooks globales, el plugin de OpenCode y los hooks de Claude/Codex/Antigravity con lo que escribiría este binario (`1` si alguna está desactualizada) |
| `sentinela guardia instalar-claude\|codex\|opencode\|antigravity` | Instala el hook `PreToolUse` en el harness (y el gate `Stop` en Claude Code y Codex) |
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
- `[taller]` — host, modo y rutas remotas del taller.
- `[disco]` — techo y suelo de caché del taller.
- `[guardia]` — modo del guard (`aviso`/`bloqueo`), si está activo y la cuota de pesados locales.
- `[local_ram]` — sesión de RAM local: activo, guardas y tamaño.
- `[overflow]` y `[[overflow.trabajadores]]` — pool efímero: sesiones, timeouts, descubrimiento y trabajadores (CPU/GPU).
- `[sync]` — binario de sincronización y exclusiones por proyecto (`.sentinelaignore`).
- `[bd]` — conexión de base de datos del taller (opcional).
- `[registro]` y `[proyectos.<id>]` — proyectos activos/ignorados/legacy, puertos, `permanente`.
- `[dev_publico]` — túnel para ver la UI sin SSH.
- `[kaggle]` — motor GPU manual: `activo`, `slug_prefijo`, `gpu_por_defecto` y `token_path` (`~/.kaggle/access_token`).
- `[plugins.<nombre>]` — plugins personales.
- `[protocolo]` y `[protocolo.excepciones]` — topes de `AGENTS*.md` del área y de las skills instaladas (`agents_max`, `skill_max`, `skill_aviso`) y techos motivados por archivo o skill.
- `[protocolo.bucle]` — convenciones de las reglas `bucle-*`: carpeta y prefijo/sufijo de la bitácora, sección y columnas de la tabla de vueltas, prefijos `V`/`H`, marcas (`monocultivo-ok`, `depende-de:`, …), `roadmap` y sus secciones; por defecto, las de la skill `bucle-mejora`.
- `[respaldo_docs]` — respaldo versionado en GitHub privado: `activo`, `repo_protocolo`, `repo_agentes`, `dir_espejo`.

Variables de entorno útiles:

- `SENTINELA_CONFIG` — ruta alternativa de configuración (opcional).
- `SENTINELA_AREA` — raíz del área de trabajo cuando no se infiere.
- `SENTINELA_PASAR=1` — escape humano de la guardia (auditado).
- `SENTINELA_ESTADO` — directorio de estado local.
- `SENTINELA_USO_LOG` — ruta del log de uso/motores.
- `SENTINELA_BIN` — binario a invocar en reinstalaciones.

## Logs y telemetría

- `motores.log` — duración y motor de cada etapa pesada (la verdad de los tiempos está aquí, no en la shell del agente).
- `uso.log` — uso de comandos; `esperas.log` — esperas en la cola pesada (titular, ventana, expiraciones).
- `overflow.log` / `overflow-estado.tsv` / `creditos.tsv` — desbordes al pool, estado y créditos.
- `guardia-bloqueos.log` — cada bloqueo de la guardia (fecha y motivo, sin el comando); `guardia-bypass.log` — cada uso de `SENTINELA_PASAR=1`.
- `taller-vigilante.log` — pasadas del vigilante y sesiones ociosas apagadas.
- Lectura: `sentinela uso --motores`, `sentinela cola`, `sentinela ruta`, `sentinela doctor`.

## Arquitectura

Un solo binario Rust (`sentinela`) en un workspace de seis crates:

| Crate | Papel |
|---|---|
| `sentinela-core` | Reglas léxicas, excepciones, hallazgos y guardia portátil. **Sin dependencias del taller** (solo crates de crates.io), `MIT OR Apache-2.0`, embebible en otros harnesses |
| `sentinela-alcance` | Alcance por `git diff`, huella y manifiesto del cambio |
| `sentinela-base` | Configuración, salud, problemas de protocolo y utilidades compartidas |
| `sentinela-infra` | Transporte, sincronización, pool y protección de disco |
| `sentinela-taller` | Mando del taller: `cargo` enrutado, cola pesada, `up`/`stop`, flota caliente, cierre y sello |
| `sentinela-cli` | El binario `sentinela`: subcomandos, hooks y guardia |

La feature `taller` (activa por defecto) añade los comandos de mando; `--no-default-features` compila el perfil público, que conserva `check`, `reglas`, `explicar`, `problemas`, `alcance`, `guardia`, `hook`, `leer`, `privacidad` y `plugin`. `sentinela-core` y `sentinela-alcance` no tienen ningún hardcodeo de máquina ni de proyecto: los valores por defecto y la configuración del taller viven en `sentinela-base` (`config.rs`, `taller.rs`), y la operación del taller en `sentinela-taller`, `sentinela-infra` y `sentinela-cli`.

## Como biblioteca

`sentinela-core` es un crate Rust `MIT OR Apache-2.0` sin dependencias del taller (solo crates de crates.io: `ignore`, `rayon`, `regex`, `serde`, `serde_json`, `toml`). Puedes vendorizarlo en tu repo para usar las reglas y la guardia portátil desde tu propio harness: [consumo de `sentinela-core`](docs/consumo-sentinela-core.md).

## Skill para agentes

El repositorio incluye una skill genérica en [`skills/sentinela/SKILL.md`](skills/sentinela/SKILL.md): cubre el perfil público, la guardia, el taller opcional y el flujo de cierre sin rutas ni hosts de ningún taller concreto. Cópiala a tu carpeta de skills (por ejemplo `~/.agents/skills/sentinela/SKILL.md`) o pásala como contexto a tu harness.

## Documentación

- [docs/taller.md](docs/taller.md) — el taller: instalación, cascada, proyectos, pool y GPU.
- [docs/integracion-harnesses-externos.md](docs/integracion-harnesses-externos.md) — contrato del hook `PreToolUse` para harnesses externos.
- [docs/consumo-sentinela-core.md](docs/consumo-sentinela-core.md) — usar `sentinela-core` como biblioteca desde otro repositorio.
- [docs/comparativa.md](docs/comparativa.md) — comparativa con otras herramientas: qué se mide, cómo y qué no se puede concluir.

## Desarrollo

- Ver `CONTRIBUTING-AGENTES.md`: una regla por archivo con fixtures `bueno.*`/`malo.*`, `sentinela check --all` en 0 antes de cada commit, commits pequeños por bloque en `main` (nada de `git add .`).
- Nunca `cargo` directo: **compilar** es `sentinela cargo check|clippy|test`; `scripts/build-release.mjs` compila Linux y `sentinela.exe` (con `cargo xwin`) y `scripts/run-cargo.mjs` es solo un shim que delega en `sentinela cargo`.
- `unwrap`, `expect`, `panic!`, `todo!()` y `dbg!` están denegados por el workspace: en producción se devuelve error; en tests se usa `assert!` o se anota `#[allow]` local con motivo.
- Estado y roadmap: `roadmap.md`. Las guías públicas están en `docs/`; el registro interno de desarrollo (`Agente/`) no forma parte de la documentación pública.

## Licencia

`MIT OR Apache-2.0`.
