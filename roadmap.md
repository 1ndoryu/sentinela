# Roadmap — sentinela

Binario único que sustituye a `workspace-manager` + `glory-sentinel` + `varsense`. Construcción
aislada por el plan `02CA-1` (Bloque B); hasta el corte (`S7`) la autoridad es la de siempre.

## Contexto

Las etapas `S0`–`S6` del plan `area-trabajo/Agente/planes/plan-disco-cola-y-gate-taller-2026-12-02.md`
se ejecutan aquí, en orden, con autovigilancia obligatoria (`sentinela check --all` en 0) desde
`S1a`. Todo el cómputo va a la VPS 89 con `scripts/run-cargo.mjs`.

## Siguiente bloque ejecutable

- [ ] `S0` — **Scaffold, contratos y compilación cruzada.** Criterio de hecho: `clippy --all-targets
  -- -D warnings` en 0, `sentinela --version` en Linux y `sentinela.exe --version` en Windows.
- [ ] `S1a` — **Motor léxico y reglas universales, seguridad y Rust.** Criterio: fixtures en verde
  y `sentinela check --all` del propio repo en 0 hallazgos.
- [ ] `S1b` — **Reglas TS/React anti-IA-slop.**
- [ ] `S1c` — **Motor CSS esencial.**
- [ ] `S2` — **Puerta única: alcance por `git diff` y caché BLAKE3.**
- [ ] `S3` — **Infraestructura de la 89: `heavy`, `sweep-dev`, `sonda`, `vigilar`.**
- [ ] `S4` — **Mando completo del taller.**
- [ ] `S5` — **Validación en sombra y estrés.**
- [ ] `S6` — **Piloto real y v1.0.0.**

## Pendientes

- Sin pendientes fuera de las etapas del plan.

## Bloqueos

- `S3` adopta lo que hoy vive como `root` en la 89 (`cm-sweep`, `cm-heavy`): el cambio real de esos
  archivos lo aplica la usuaria en `S7`, no este repo.

## Planes activos

- `area-trabajo/Agente/planes/plan-disco-cola-y-gate-taller-2026-12-02.md` — etapas `S0`–`S7`.
