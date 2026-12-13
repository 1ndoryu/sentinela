# Roadmap — sentinela

Binario único que sustituye a `workspace-manager` + `glory-sentinel` + `varsense`. Construcción
aislada por el plan `02CA-1` (Bloque B); hasta el corte (`S7`) la autoridad es la de siempre.

## Contexto

Las etapas `S0`–`S6` del plan `area-trabajo/Agente/planes/plan-disco-cola-y-gate-taller-2026-12-02.md`
se ejecutan aquí, en orden, con autovigilancia obligatoria (`sentinela check --all` en 0) desde
`S1a`. Todo el cómputo va a la VPS 89 con `scripts/run-cargo.mjs`.

## Siguiente bloque ejecutable

- [ ] `S2-bis` (resto) — **Terminar el blindaje.** Hecho el 2026-12-13: huella de blobs de código,
  filtro de docs, capas, filtro de módulo, etapas por `stack`, citado de `prueba.rs` y
  autovigilancia en 0. Falta: índices globales filtrados a tocados en `motor.rs`, `avisos` pisados,
  `excepciones.rs` endurecido, reglas `supresion-sin-justificacion` / `test-desactivado-o-vacio` /
  `import-circular`, cola FIFO + `.owner` rico en `sentinela-infra`, puerta única en 1 SSH, y el
  aviso de tests lentos (> 30 s). Criterio: checklist de `S2-bis` del plan en verde y `0` hallazgos.
- [ ] `S4` — **Mando completo del taller.** Faltan `close`, `ignore`/`unignore`, `doctor`,
  `problemas`, `alta`, `hook` y `self-install`; el resto ya existe.

## Pendientes

- [ ] `S5` — **Validación en sombra y estrés.** Depende de `S4`.
- [ ] `S6` — **Piloto real y v1.0.0.** Depende de `S5`.
- [ ] `S0-auto-sync` — **Sincronizar `~/.config/sentinela/config.toml` laptop → 89 por hash.** Criterio
  de hecho: cambiar la config en el laptop y que la 89 reciba la copia (`0600`) antes del siguiente
  comando remoto.
- [ ] `S1a-remoto` — **Dar remoto a `sentinela` y empujar.** Criterio de hecho: `git remote -v` con
  un remoto propio y `main` empujada; hoy el repo solo tiene historia local.

## Bloqueos

- `S3` adopta lo que hoy vive como `root` en la 89 (`cm-sweep`, `cm-heavy`): el cambio real de esos
  archivos lo aplica la usuaria en `S7`, no este repo.
- `S7` (corte global) necesita OK explícito y una ventana sin otros agentes; además el lote `root` de
  `S7.2` lo aplica la usuaria.

## Planes activos

- `area-trabajo/Agente/planes/plan-disco-cola-y-gate-taller-2026-12-02.md` — etapas `S0`–`S7`.
