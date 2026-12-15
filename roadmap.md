# Roadmap — sentinela

Binario único que sustituye a `workspace-manager` + `glory-sentinel` + `varsense`. Corte hecho
el 2026-12-14 por decisión de la usuaria («haz el corto»): `sentinela` es el gate oficial en
beta y Sentinel/VarSense son legacy sin uso (ver `AGENTS.md` §7 del área).

## Contexto

El plan `area-trabajo/Agente/planes/completados/plan-disco-cola-y-gate-taller-2026-12-02.md`
(`S0`–`S7`, `M1`) se cerró el 2026-12-15; la evidencia está en
`Agente/completados/tareas-2026-12-14.md` y `Agente/completados/tareas-2026-12-15.md`.
El host del taller es la VPS principal (66); la 89 está fuera de servicio.

**Estado del gate (2026-12-15, plan de consolidación cerrado):** `check --all` sobre `sentinela` exit 0
(`rs=166`), `clippy -D warnings` verde, `cargo test --workspace` 362 en verde, binarios instalados en 66 y portátil, `check --todos` 21 proyectos en 1 SSH, guard en `bloqueo`, hooks globales y `PreToolUse` activos. Beta: todo error o falso positivo en uso
real se corrige aquí en la misma tarea.

## Siguiente bloque

- (ninguno)

## Pendientes

- [ ] `SG-1` — **Corregir `sentinela cargo` lanzado dentro de la propia 66: `mutagen::asegurar` busca `C:/Users/<usuario>/bin/mutagen/mutagen.exe` y falla con `os error 2`.** Desde el portátil funciona; en la 66 no debe intentar usar Mutagen. Hecho cuando `sentinela cargo check` ejecutado dentro de la 66 complete sin error.

## Bloqueos

- La VPS 89 está fuera de servicio desde el 2026-12-14; el taller vive en la principal (66).
  No se reabre sin decisión de la usuaria.
- El respaldo de datos de la 89 no se puede hacer (fuera de servicio).

## Planes activos

- (ninguno)
