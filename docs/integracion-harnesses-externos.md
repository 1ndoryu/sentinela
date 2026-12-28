# Integración de `sentinela` con harnesses externos

Guía del perfil público: no requiere `config.toml`, SSH ni servicios externos. Cubre los
hooks `PreToolUse` de Claude Code, Codex, OpenCode y Antigravity, y el hook `pre-push` de Git.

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

## 7. Verificación y desinstalación

- Verifica que el hook responde antes de confiar en él:
  `sentinela guardia comprobar -- <comando>` y una prueba real con el harness.
- Para desactivar la guardia sin desinstalar el hook: `sentinela guardia off` (la marca local
  se respeta aunque no exista `config.toml`).
- Para quitar un hook de harness, elimina la entrada correspondiente de su archivo de
  configuración (`~/.claude/settings.json`, `hooks.json` o el plugin de OpenCode) o vuelve a
  ejecutar el instalador tras limpiar el archivo.
- Si un comando legítimo queda bloqueado, usa `SENTINELA_PASAR=1` de forma puntual y revisa
  `guardia-bloqueos.log` para ajustar la política.

## 8. Como biblioteca

Si tu harness no es uno de los cuatro, puedes integrar `sentinela-core` directamente:
[consumo de `sentinela-core`](consumo-sentinela-core.md). Expone el análisis en
memoria y la evaluación portátil de comandos sin depender del binario.
