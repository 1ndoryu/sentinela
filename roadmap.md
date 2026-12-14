# Roadmap — sentinela

Binario único que sustituye a `workspace-manager` + `glory-sentinel` + `varsense`. Construcción
aislada por el plan `02CA-1` (Bloque B); hasta el corte (`S7`) la autoridad es la de siempre.

## Contexto

Las etapas `S0`–`S7` del plan `area-trabajo/Agente/planes/plan-disco-cola-y-gate-taller-2026-12-02.md`
se ejecutan aquí, en orden, con autovigilancia obligatoria (`sentinela check --all` en 0) desde
`S1a`. Todo el cómputo va a la VPS 89 con `scripts/run-cargo.mjs`.

## Siguiente bloque ejecutable

- [ ] `S6` — **Piloto real, convivencia 48–72 h y Go/No-Go `v1.0.0`.** Criterio de hecho: cuatro
  tareas reales (Rust, fullstack, TS y solo-docs) cerradas con `sentinela check` + `close`, cero
  escapes críticos frente a `Arranque gate`, `self-install` y `hook` probados en real, y la puerta
  cuantitativa del plan en verde. Necesita días de uso, no solo código.
- [ ] `S4-resto` — **Cerrar los huecos de `S4`:** `.exe` de Windows (`self-install` y `app` para
  binarios CLI con `--target x86_64-pc-windows-msvc`; hoy no hay toolchain MSVC en el portátil),
  `sentinela taller cambiar-host`, `config migrar --aplicar`, `run`/`guardia` y el resto de `close`
  (privacidad `--staged`, supresiones del diff, ramas sueltas, procesos propios). Evidencia del
  límite en la sección «Límite de este entorno» del plan.

## Pendientes

- [x] `S5-resto` — **Cerrado el 2026-12-13.** Muestra de 60 hallazgos revisada a mano con **2
  falsos positivos = 3,3 %** (umbral `< 5 %`), `n-plus-1-query` sin marcar `<select` en
  expresiones regulares, y comparación con `varsense` sustituida por cobertura de reglas (su
  binario no tiene build en la 89). Detalle en `Agente/completados/validacion-sombra-2026-12-13.md`
  §7; códigos `0/1/2/75` verificados en §9 y la mutación de cada test en §10.
- [ ] `S7` — **Corte global.** Reservado a la usuaria (OK explícito y lote `root`).
- [ ] `S0-auto-sync` — **Sincronizar `~/.config/sentinela/config.toml` laptop → 89 por hash.** Criterio
  de hecho: cambiar la config en el laptop y que la 89 reciba la copia (`0600`) antes del siguiente
  comando remoto.

## Hecho recientemente

- `S5-auditoría` (2026-12-14): barrido del taller de punta a punta (23/23 proyectos con `rc=1` y su
  línea `escaneados:`, 0 errores), 20 218 hallazgos (6 678 propios), **298 tests**, `clippy
  --all-targets -D warnings` en 0 y `check --all` sobre `sentinela` en 0. Los 24 tests de reglas
  corregidas se mutaron uno a uno: fallan sin el arreglo y pasan con él. Ocho de esos tests no
  distinguían el cambio (no llegaban a la rama nueva) y se reforzaron. `build-release.mjs` ahora
  pasa `--target x86_64-pc-windows-msvc` y falla si falta el `.exe`.

- `S1a-remoto` (2026-12-13): `main` empujado a `origin` (`github.com/1ndoryu/sentinela`); el respaldo
  que faltaba antes de `S6`/`S7` ya existe.
- `S5-cierre` (2026-12-13): muestra final de 60 hallazgos (semilla 1414) sobre el binario con las
  24 reglas afinadas → **2 falsos positivos = 3,3 %** (`< 5 %` del plan), con 20 226 hallazgos
  totales y **6 678 propios** (−19 % desde la primera pasada, sin perder detecciones: los tests de
  cada regla siguen verdes). Última pasada de arreglos con test: `promise-sin-catch` (segundo
  argumento en la línea siguiente), `css-clase-huerfana` (clases de librería en runtime),
  `css-var-indefinida` (`--spacing` y `--tw-*` de Tailwind v4), `fetch-sin-timeout` (`{ headers,
  signal }`) y alias `any-type-explicito`. Códigos `0/1/2/75` verificados en el binario instalado.
  Batería final: **289 tests**, `clippy -D warnings` en 0 y `check --all` sobre `sentinela` en 0.
- `S5` (2026-12-13): 23 proyectos medidos en la 89 (26 473 hallazgos; peor caso 4,75 s y 64 MB),
  regresión CSS cross-file en 0 falsos positivos, estrés de 4 agentes en el mismo repo y de 3
  `heavy` en paralelo, y **8 defectos corregidos con test**: `check` delegándose a sí mismo en un
  repo con `.git` dentro de la réplica, clase huérfana con el consumidor fuera del alcance, cola
  local marcada como fuga, `return false` como éxito, pruebas y scripts marcados como producción,
  `.freebuff` y código generado analizados, `sql-interpolado` sobre escapadores y métodos, y la
  regla nueva `eval-en-codigo`. 259 tests y `clippy -D warnings` en 0; `check --all` exit 0.

- `S2-bis` (2026-12-13): huella de blobs de código, clasificador por capas, etapas por `stack`,
  filtro de módulo, citado de `prueba.rs`, aviso de tests > 30 s, `excepciones.rs` endurecido,
  índice CSS completado con el árbol y filtrado a lo tocado, `avisos` sin pisarse, 5 reglas nuevas
  (`supresion-sin-justificacion`, `test-desactivado-o-vacio`, `import-circular`, `fan-out-excesivo`,
  `cast-doble-inseguro`), `sugerencia` + `explicar`, cola FIFO con `.owner` rico y eficiencia de
  perfiles en `higiene-cargo`. **250 tests, `clippy -D warnings` limpio, `check --all` exit 0.**
- `S4` (2026-12-13): `ignore`/`unignore`, `alta` (plan/`--aplicar`), `doctor`, `problemas`,
  `hook install`/`verificar`, `bloqueo` (`75`), lock por proyecto en `cargo`/`up`/`stop`/`app`,
  sufijos `.prev`/`.bad` y `self-install` completo con rollback. Probado con casos que deben fallar
  y pasar en la 89 (ver plan, «Límite de este entorno»). Falta el `.exe` Windows y los comandos
  listados en `S4-resto`.

## Bloqueos

- `S3` adopta lo que hoy vive como `root` en la 89 (`cm-sweep`, `cm-heavy`): el cambio real de esos
  archivos lo aplica la usuaria en `S7`, no este repo.
- `S7` (corte global) necesita OK explícito y una ventana sin otros agentes; además el lote `root` de
  `S7.2` lo aplica la usuaria.
- `.exe` de Windows: este entorno no tiene toolchain MSVC ni `cargo-xwin` utilizable; sin eso no se
  puede compilar ni probar el binario Windows desde aquí.

## Planes activos

- `area-trabajo/Agente/planes/plan-disco-cola-y-gate-taller-2026-12-02.md` — etapas `S0`–`S7`.
