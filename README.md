# sentinela

`sentinela` es un binario Rust para dos tareas: analizar código con reglas léxicas y
proteger a un agente de comandos destructivos. Este perfil funciona **sin `config.toml`**,
sin SSH y sin servicios externos: solo necesitas el binario y un repositorio Git.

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

Ese build compila el perfil público sin la feature `taller` (activa por defecto). Si ya tienes
`sentinela` en el `PATH`, usa `sentinela` en lugar de `./target/release/sentinela`. Los comandos
que necesitan el taller responden con un mensaje claro y código de salida `2` cuando el binario se
compiló sin esa feature.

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

Códigos de salida: `0` correcto, `1` hallazgos o fallo, `2` uso o configuración inválida,
`75` bloqueo deliberado de la guardia.

## Plugins personales

Declara herramientas propias en `[plugins.<nombre>]` de `~/.config/sentinela/config.toml`. Cada
plugin declara `comando` (lista argv, sin shell), `directorio` opcional y `descripcion` opcional:

```toml
[plugins.mi-plugin]
comando = ["node", "herramientas/plugin.mjs"]
directorio = "/ruta/a/mi-plugin"
descripcion = "Validador personal"
```

`sentinela plugin` lista los plugins configurados; `sentinela plugin <nombre> [args...]` ejecuta
el comando con esos argumentos y devuelve su código de salida. El núcleo no conoce ningún plugin
concreto.

## Integración con harnesses

Los cuatro adaptadores son idempotentes y no necesitan `config.toml`:

| Harness | Instalación | Hook que ejecuta |
|---|---|---|
| Claude Code | `sentinela guardia instalar-claude` | `sentinela guardia hook-claude` en `PreToolUse` (matcher `Bash`) |
| Codex | `sentinela guardia instalar-codex` | `sentinela guardia hook-codex` en `PreToolUse` (matcher `Bash`) |
| OpenCode | `sentinela guardia instalar-opencode` | Plugin local que invoca `sentinela guardia hook-claude` |
| Antigravity | `sentinela guardia instalar-antigravity` | `sentinela guardia hook-antigravity` en `PreToolUse` |

El escape humano es `SENTINELA_PASAR=1` y queda auditado. La guía completa —contrato de
entrada/salida, rutas de configuración, verificación y desinstalación— está en
[Agente/documentacion/operacion/integracion-harnesses-externos-2026-12-26.md](Agente/documentacion/operacion/integracion-harnesses-externos-2026-12-26.md).

## Guardia en shells de login (Capy)

Capy ejecuta `tools.capy.bash` con `bash -lc`, que no lee `~/.bashrc`. Para que la guardia
actúe también ahí y en cualquier shell de login:

```bash
scripts/guardia-capy.sh instalar    # añade el bloque a ~/.bash_profile y ~/bin/git
scripts/guardia-capy.sh verificar   # prueba bloqueos (75), inocuos (0) y SENTINELA_PASAR=1
scripts/guardia-capy.sh desinstalar # quita el bloque y el wrapper; deja backup
```

El wrapper `~/bin/git` es necesario porque Capy define su propio `git()` después del perfil
(para la coautoría); el wrapper aplica la guardia por `PATH` sin pisar ese `git()`.

## Cuota de pesados locales y protección de disco

La guardia limita los comandos pesados locales (`cargo`/`rustc`, `npm` pesado, `python`/`pip`/`pytest`…) con una cuota configurable en `[guardia]` de `config.toml`:

- `cuota_activa` (por defecto `true`), `cuota_por_ventana` (`1`), `cuota_ventana_min` (`60`) y `cuota_modo` (`bloqueo`).
- El guard de disco es duro y no se desactiva por configuración ni con `SENTINELA_PASAR=1`: un pesado local solo puede escribir target/caché en `R:` (sesión montada, al menos 0,5 GB libres y 4 GB de RAM libre); `C:` y otros discos se rechazan con `75` y sugerencia de `sentinela run --colab` o `sentinela cargo`.
- Los remotos (66/Colab) no pasan por este guard local.

## Hooks de Git

```bash
sentinela hook install          # escribe .git/hooks/pre-push del repo actual
sentinela hook install --global # escribe los hooks globales de sentinela
sentinela hook verificar        # comprueba el sello del estado actual
```

Si el repo tiene `core.hooksPath` configurado, Git ignora `.git/hooks`: `sentinela hook
install` local lo detecta, no pisa los hooks globales y te dice cómo seguir (`--global` o
quitar `core.hooksPath`).

## Configuración y variables

No hace falta `config.toml` para los comandos de esta guía. Variables útiles:

- `SENTINELA_CONFIG` — ruta alternativa de configuración (opcional).
- `SENTINELA_AREA` — raíz del área de trabajo cuando no se infiere.
- `SENTINELA_PASAR=1` — escape humano de la guardia (auditado).
- `SENTINELA_ESTADO` — directorio de estado local.

## Como biblioteca

`sentinela-core` es un crate Rust `MIT OR Apache-2.0` sin dependencias externas. Puedes
vendorizarlo en tu repo para usar las reglas y la guardia portátil desde tu propio harness:
[consumo de `sentinela-core`](Agente/documentacion/operacion/consumo-sentinela-core-2026-12-26.md).

## Licencia

`MIT OR Apache-2.0`.
