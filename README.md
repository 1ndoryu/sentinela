# sentinela

Gate y mando del taller en un solo binario Rust: análisis léxico de reglas, clasificación de
alcance por `git diff`, cola `heavy` y limpieza `sweep-dev` de la VPS principal, y el mando operativo
(`up`, `stop`, `status`, `app`, `close`…).

**Estado: beta (`0.1.0`), gate oficial desde el 2026-12-14 por decisión de la usuaria.**
Sentinel y VarSense son **legacy: no se usan**. `sentinela` puede tener errores y falsos
positivos; cuando aparecen se corrigen en este repo (regla o código, con prueba) y se reinstala
con `self-install`. No hay convivencia de 48–72 h ni puerta `v1.0.0` pendiente: el «corte» ya
está hecho en protocolo (`AGENTS.md` §7). Lo que queda fuera de este repo es el lote `root`
de aislamiento en la 66 (`M1`), que aplica la usuaria.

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
