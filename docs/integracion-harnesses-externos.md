# Integración de `sentinela` con harnesses externos

Guía del perfil público: no requiere `config.toml`, SSH ni servicios externos. Cubre los
hooks `PreToolUse` de Claude Code, Codex, OpenCode y Antigravity, el plugin de hooks de Capy, el
hook `pre-push` de Git, el gate en el finish (`Stop`) y los hechos de runtime tras un edit
fallido (`PostToolUse`).

## 1. Contrato de la guardia

La guardia evalúa un comando antes de que el harness lo ejecute. El hook lee un JSON por
`stdin` con el evento `PreToolUse` y el comando propuesto, y responde por `stdout` con la
decisión del harness:

- **Permitir:** respuesta de allow del harness (`permissionDecision: "allow"` en Claude/Codex,
  `decision: "allow"` en Antigravity, o el formato que espere el plugin de OpenCode).
- **Bloquear:** respuesta de deny con el motivo; el comando no se ejecuta.
- **Código de salida:** `0` cuando el hook respondió; un fallo del hook no debe tumbar el
  harness.

La política es la misma para todos: `git` destructivo, `rm -rf` crítico, tuberías de descarga
a intérprete, `ssh` directo, trabajos pesados locales y comandos legacy. El escape humano es
`SENTINELA_PASAR=1` y queda registrado en `guardia-bypass.log`.

Prueba rápida sin harness:

```bash
sentinela guardia comprobar -- git reset --hard   # 75 (bloqueado)
sentinela guardia comprobar -- git status         # 0 (permitido)
```

## 2. Claude Code

```bash
sentinela guardia instalar-claude
```

- Escribe `~/.claude/settings.json` (o `$CLAUDE_CONFIG_DIR/settings.json` si defines esa
  variable) con un grupo `hooks.PreToolUse` de matcher `Bash` y comando
  `sentinela guardia hook-claude`.
- Es idempotente: si el hook ya existe, no duplica ni reescribe el archivo.
- El hook `hook-claude` lee el JSON de `PreToolUse` por `stdin` y responde con
  `permissionDecision` `allow` o `deny`.

## 3. Codex

```bash
sentinela guardia instalar-codex
```

- Escribe `hooks.json` con `hooks.PreToolUse`, matcher `Bash` y comando
  `sentinela guardia hook-codex`.
- La respuesta usa `hookSpecificOutput.hookEventName = "PreToolUse"` y
  `permissionDecision` `allow` o `deny` con `permissionDecisionReason`.
- Idempotente: detecta el comando existente y no lo duplica.

## 4. OpenCode

```bash
sentinela guardia instalar-opencode
```

- Instala el plugin local de OpenCode; el plugin invoca `sentinela guardia hook-claude`.
- Si ya existe una instalación, el comando es idempotente y deja el siguiente paso indicado.

## 5. Antigravity

```bash
sentinela guardia instalar-antigravity
```

- Escribe `hooks.json` con `sentinela-guardia.PreToolUse` y comando
  `sentinela guardia hook-antigravity`.
- La respuesta es `{"decision":"allow"}` o `{"decision":"deny","reason":"…"}`.

## 6. Hook `pre-push` de Git

```bash
sentinela hook install          # .git/hooks/pre-push del repo actual
sentinela hook install --global # hooks globales de sentinela
sentinela hook verificar        # comprueba el sello del estado actual
```

El hook local escribe `.git/hooks/pre-push` y lo deja ejecutable. Si el repo tiene
`core.hooksPath` configurado, Git ignora `.git/hooks`: `sentinela hook install` local lo
detecta, **no pisa los hooks globales** y pide usar `--global` o quitar `core.hooksPath` con
`git config --unset core.hooksPath`.

### SARIF para CI

`sentinela check --sarif` imprime el mismo resultado que `--json` como SARIF 2.1.0: un `run` con
`tool.driver.rules[]` (id, nombre, descripción y arreglo de cada regla presente) y `results[]` con
regla, nivel `error`, ruta, línea y mensaje. El stdout queda solo con el documento (la línea de
`escaneados` y los avisos van a stderr) para subirlo tal cual a GitHub code scanning
(`github/codeql-action/upload-sarif`) o a cualquier consumidor de SARIF. No se combina con `--json`
ni con `--todos`, conserva el código de salida (`0` limpio, `1` con hallazgos) y no cambia la
salida por defecto.

## 7. Gate en el finish (`Stop`)

El hook `pre-push` mide lo que sale del portátil; el gate del finish mide lo que el agente da por
terminado. Los tres subcomandos leen el JSON del harness por `stdin` (con `cwd`) y responden:

| Harness | Subcomando | Rechazo | Paso |
| --- | --- | --- | --- |
| Claude Code | `sentinela hook stop-claude` | exit `2` y el motivo por `stderr` | exit `0` |
| Codex | `sentinela hook stop-codex` | `{"decision":"block","reason":"…"}` por `stdout` | exit `0` sin salida |
| OpenCode | `sentinela hook stop-opencode` | `{"decision":"block","reason":"…"}` por `stdout` | `{"decision":"allow"}` |

Rechaza cuando el repo está bajo el protocolo (`sentinela.toml` propio o un ancestro con
`AGENTS.md` y `AGENTS-detalle.md`) y se cumple alguna de las tres:

- `sentinela check --solo-nuevo` falla sobre las líneas añadidas del diff: el motivo lista hasta
  cinco hallazgos y pide `sentinela check`.
- El código actual no tiene sello vigente de análisis (mismo cálculo que `sentinela hook verificar`:
  `Huella` + `cache::leer`): el motivo trae la huella corta y pide `sentinela check` y
  `sentinela test`.
- Quedan invariantes de protocolo en disco (mismo criterio que `sentinela close`, sin red):
  `roadmap.md` o la bitácora/planes activos sobre su tope, secciones o `- [x]` inválidos, plan
  terminado sin archivar, `bucle-hito` (`>= 8` vueltas sin hito), `git-sin-push` (`ahead >= 5`) o
  un `AGENTS*.md`/skill tocado hace menos de 10 minutos que quedó sobre su tope. Las reglas
  `bucle-*` leen la bitácora, la tabla de vueltas y el `roadmap.md` con las convenciones de
  `[protocolo.bucle]` (por defecto `Agente/documentacion/bucle-*.md` y `Registro de vueltas`). El
  motivo lista hasta cinco hallazgos y pide `sentinela problemas`.

Deja pasar los cambios que solo tocan docs o scripts de herramientas, los repos fuera del
protocolo y el segundo `Stop` de la misma vuelta (`stop_hook_active: true`), para no hacer bucle.
`SENTINELA_PASAR=1` es el escape humano.

Los instaladores dejan el gate cableado: `sentinela guardia instalar-claude` añade `hooks.Stop`
con `sentinela hook stop-claude` y `sentinela guardia instalar-codex` añade `hooks.Stop` con
`sentinela hook stop-codex` (idempotentes). El plugin de OpenCode engancha
`ctx.session.hook("experimental.idle", …)`: si el gate responde `block`, devuelve el motivo al
agente con `ctx.session.synthetic` una sola vez por sesión.

## 8. Hechos de runtime tras un edit fallido (`PostToolUse`)

`sentinela guardia instalar-claude` añade `hooks.PostToolUse` y `hooks.PostToolUseFailure` con el
matcher `Edit|MultiEdit|Write|NotebookEdit` y el comando `sentinela hook post-claude`. El hook lee
el JSON del evento por `stdin` (`tool_name`, `tool_input` con `file_path`/`old_string`, `cwd` y
`error` o `tool_response`) y solo actúa si la herramienta falló y es de edición o escritura:

- **`edit-mismatch`:** si el archivo existe y `old_string` no coincide, devuelve las líneas
  actuales numeradas alrededor de la línea más parecida; si aparece varias veces, lista las líneas
  donde aparece y pide más contexto; si coincide una sola vez, dice la línea y que falló por otro
  motivo.
- **`missing-path`:** si la ruta no existe, lista las entradas cercanas de la carpeta existente
  más próxima (o indica qué carpeta falta).

La respuesta va por `stderr` con exit `2` (Claude Code se lo muestra al agente) y se recorta a
2 KiB. Un edit que pasó, una herramienta que no edita o un JSON ilegible salen `0` en silencio;
`SENTINELA_PASAR=1` es el escape humano.

## 9. Verificación y desinstalación

- Verifica que el hook responde antes de confiar en él:
  `sentinela guardia comprobar -- <comando>` y una prueba real con el harness.
- Para desactivar la guardia sin desinstalar el hook: `sentinela guardia off` (la marca local
  se respeta aunque no exista `config.toml`).
- Para quitar un hook de harness, elimina la entrada correspondiente de su archivo de
  configuración (`~/.claude/settings.json`, `hooks.json` o el plugin de OpenCode) o vuelve a
  ejecutar el instalador tras limpiar el archivo.
- Si un comando legítimo queda bloqueado, usa `SENTINELA_PASAR=1` de forma puntual y revisa
  `guardia-bloqueos.log` para ajustar la política.

## 10. Como biblioteca

Si tu harness no es uno de los cuatro, puedes integrar `sentinela-core` directamente:
[consumo de `sentinela-core`](consumo-sentinela-core.md). Expone el análisis en
memoria y la evaluación portátil de comandos sin depender del binario.
## 11. Capy (plugin de hooks)

Capy admite hooks `PreToolUse` (`beforeTool`) en plugins con `plugin.json` →
`extensions["ai.capy"].hooks`. El repo trae uno mínimo en [`capy-plugin/`](../capy-plugin/):
`beforeTool` con matcher `bash` que pasa el comando a `sentinela guardia hook-claude` (el mismo
JSON que Claude Code: `tool_name`, `tool_input.command` y `cwd`) y bloquea con el motivo que
devuelve por `stderr` cuando el binario sale `2` (modo `bloqueo`). Si `sentinela` no está en la
máquina, `bash` sale `127` y el comando pasa: el hook nunca bloquea por su cuenta.

Instalación (el plugin se guarda desde un hilo de Capy; el binario no lo instala):

1. Desde un hilo de Capy con el repo a mano: `tools.plugin.save({ path: "<repo>/capy-plugin" })`
   valida `plugin.json` y compila `hooks.js`; devuelve `review_path` (`/settings/mcp/add/<id>`).
2. Abre esa página en Capy, revisa el hook y añádelo como **Only me** (ámbito de usuario). En un
   dispositivo emparejado hay que aprobar esa versión del plugin en `Settings → Devices`; un
   cambio en cualquier archivo del plugin pide aprobación nueva.
3. Abre un hilo nuevo y prueba un comando vetado (p. ej. `git push --force` o `cargo build`): el
   hook lo bloquea con el motivo de la guardia. `sentinela guardia off` lo deja pasar sin tocar
   el plugin.

El plugin no sustituye a `scripts/guardia-capy.sh`: ese bloque de `~/.bash_profile` cubre los
shells de login; el plugin cubre el `bash` de Capy aunque el comando no pase por un shell de
login. El escape humano sigue siendo `SENTINELA_PASAR=1` (lo lee `hook-claude`, también desde el
plugin).
