# Roadmap — sentinela

Binario único que sustituye a `workspace-manager` + `glory-sentinel` + `varsense`. Construcción
aislada por el plan `02CA-1` (Bloque B); hasta el corte (`S7`) la autoridad es la de siempre.

## Contexto

Las etapas `S0`–`S7` del plan `area-trabajo/Agente/planes/plan-disco-cola-y-gate-taller-2026-12-02.md`
se ejecutan aquí, en orden, con autovigilancia obligatoria (`sentinela check --all` en 0) desde
`S1a`. Todo el cómputo va a la VPS 89 con `scripts/run-cargo.mjs`.

## Siguiente bloque ejecutable

- [ ] `S5` — **Validación en sombra y estrés.** Depende de `S2-bis` y `S4`, ya hechos en lo
  ejecutable. Criterio de hecho: paridad contra Sentinel + VarSense en un repo real, `--touched`
  CSS cross-file sin falsos positivos, latencia/caché por archivo medida, repo con espacios, y
  estrés multi-agente (2 en el mismo repo, 3 en repos distintos) sin interbloqueos ni `75` falsos.
- [ ] `S4-resto` — **Cerrar los huecos de `S4`:** `.exe` de Windows (`self-install` y `app` para
  binarios CLI con `--target x86_64-pc-windows-msvc`; hoy no hay toolchain MSVC en el portátil),
  `sentinela taller cambiar-host`, `config migrar --aplicar`, `run`/`guardia` y el resto de `close`
  (privacidad `--staged`, supresiones del diff, ramas sueltas, procesos propios). Evidencia del
  límite en la sección «Límite de este entorno» del plan.

## Pendientes

- [ ] `S6` — **Piloto real y v1.0.0.** Depende de `S5`.
- [ ] `S7` — **Corte global.** Reservado a la usuaria (OK explícito y lote `root`).
- [ ] `S0-auto-sync` — **Sincronizar `~/.config/sentinela/config.toml` laptop → 89 por hash.** Criterio
  de hecho: cambiar la config en el laptop y que la 89 reciba la copia (`0600`) antes del siguiente
  comando remoto.

## Hecho recientemente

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
