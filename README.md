# sentinela

Gate y mando del taller en un solo binario Rust: análisis léxico de reglas, clasificación de
alcance por `git diff`, cola `heavy` y limpieza `sweep-dev` de la VPS principal, y el mando operativo
(`up`, `stop`, `status`, `app`, `close`…) que hoy vive en `workspace-manager` y `rcargo.mjs`.

Es un repo aislado mientras se construye (fases `S0`–`S6` del plan `02CA-1`). Hasta el corte
oficial (`S7`) la autoridad sigue siendo `glory-sentinel` + `varsense` + `workspace-manager`:
sentinela solo se prueba en modo sombra.

## Crates

| Crate | Papel |
|---|---|
| `sentinela-core` | Motor léxico, reglas (1 regla = 1 archivo < 150 líneas + fixtures) |
| `sentinela-alcance` | Clasificador de alcance por `git diff` y caché BLAKE3 |
| `sentinela-infra` | `heavy`, `sweep-dev`, `sonda`, `vigilar` en la VPS principal |
| `sentinela-taller` | Transporte al taller, arranques, artefactos, cierre |
| `sentinela-cli` | Binario `sentinela` |

## Compilar

Todo el cómputo va a la VPS principal, nunca al portátil:

```
node scripts/run-cargo.mjs check
node scripts/run-cargo.mjs clippy --all-targets -- -D warnings
node scripts/run-cargo.mjs test
node scripts/build-release.mjs          # Linux + sentinela.exe (cargo xwin)
```

## Configuración

`~/.config/sentinela/config.toml` (0600) y su ejemplo en `config/config.global.ejemplo.toml`.
`config/` del repo no guarda nada privado.
