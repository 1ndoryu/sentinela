# Roadmap — sentinela

Binario único que sustituye a `workspace-manager` + `glory-sentinel` + `varsense`. Corte hecho
el 2026-12-14 por decisión de la usuaria («haz el corto»): `sentinela` es el gate oficial en
beta y Sentinel/VarSense son legacy sin uso (ver `AGENTS.md` §7 del área).

## Contexto

El plan `area-trabajo/Agente/planes/completados/plan-disco-cola-y-gate-taller-2026-12-02.md`
(`S0`–`S7`, `M1`) se cerró en lo relativo a este repo; la evidencia está en
`Agente/completados/tareas-2026-12-14.md` y `Agente/completados/tareas-2026-12-15.md`.
El host del taller es la VPS principal (66); la 89 está fuera de servicio.

**Estado del gate (2026-12-15, `main` empujado `4c04504`):** `cargo test` del paquete `cargo`
en verde (7 pruebas), `check --all` sobre `sentinela` exit 0 (`rs=164`), binarios instalados en
66 (`973cc6c7…`) y portátil (`079bfc22…`), `status`/`doctor`/`puertos`/`config doctor` verdes.

## Siguiente bloque ejecutable

- [ ] `M1-cierre` — **Verificación en vivo del taller aislado en la 66.** Medir que un build
  Rust corre dentro de `taller.slice` (`Nice=15`, `OOMScoreAdjust=500`, `CPUQuota=50%`), que
  `sentinela sweep-dev --dry-run` no toca Docker ni Coolify y que los 5 sitios (`padel`,
  `guillermo`, `cap`, `inmobiliaria`, `wandorius`) siguen en verde. Criterio: salida pegada en
  `Agente/completados/tareas-2026-12-15.md`. Dueño: este repo (solo verificación).

## Pendientes

- [ ] `M1-coolify-manager` — **Comprobar imagen local y esperar el arranque en
  `coolify-manager-rs`.** Hecho en código (`services/espera_arranque.rs`, wiring en `stop`,
  `restart`, `redeploy`); falta `cargo check`/`cargo test` verdes, construir e instalar el
  `.exe` con `sentinela app coolify-manager-rs` y commit. Criterio: pruebas nuevas en verde y
  binario instalado.

## Bloqueos

- La VPS 89 está fuera de servicio desde el 2026-12-14; el taller vive en la principal (66).
  No se reabre sin decisión de la usuaria.
- El respaldo de datos de la 89 no se puede hacer (fuera de servicio).

## Planes activos

- Ninguno en este repo. El plan del área quedó archivado en
  `area-trabajo/Agente/planes/completados/plan-disco-cola-y-gate-taller-2026-12-02.md`.
