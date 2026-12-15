# Roadmap — sentinela

Binario único que sustituye a `workspace-manager` + `glory-sentinel` + `varsense`. Corte hecho
el 2026-12-14 por decisión de la usuaria («haz el corto»): `sentinela` es el gate oficial en
beta y Sentinel/VarSense son legacy sin uso (ver `AGENTS.md` §7 del área).

## Contexto

El plan `area-trabajo/Agente/planes/completados/plan-disco-cola-y-gate-taller-2026-12-02.md`
(`S0`–`S7`, `M1`) se cerró el 2026-12-15; la evidencia está en
`Agente/completados/tareas-2026-12-14.md` y `Agente/completados/tareas-2026-12-15.md`.
El host del taller es la VPS principal (66); la 89 está fuera de servicio.

**Estado del gate (2026-12-15, `main` empujado):** `check --all` sobre `sentinela` exit 0
(`rs=164`), binarios instalados en 66 (`973cc6c7…`) y portátil (`079bfc22…`),
`status`/`doctor`/`puertos`/`config doctor` verdes. Beta: todo error o falso positivo en uso
real se corrige aquí en la misma tarea.

## Siguiente bloque

- [ ] `15CA-1` — **Añadir soporte de `.sentinelaignore` en descubrimiento, huella y cierre.**
  Regla de subcarpeta vacía (ignora todo), patrones estilo `.gitignore`, protección en raíz vacía, sin afectar `problemas` ni `.gitignore`.
  · prioridad: alta · urgencia: normal

## Pendientes

- [ ] `15CA-2` — **Añadir `sentinela check --todos` en 1 solo SSH con tabla y `--json` sobre todos los proyectos activos.**
  Dar de alta `sentinela` en `[[registro.proyectos]]`, delegar una sola vez a `sentinela check --todos --en-taller` en la 66 y emitir `Proyecto | Hallazgos | Reglas principales | Tiempo` + total.
  · prioridad: alta · urgencia: normal · depende-de: 15CA-1

- [ ] `15CA-3` — **Retirar doble SSH Guard de PowerShell y activar `sentinela guardia` en modo `bloqueo`.**
  Ampliar `guardia.rs` (`ssh`/`scp`/`sftp`, `pnpm`/`npm install`, Git destructivo, legacy; `coolify-manager` permitido), crear `scripts/guardia.ps1` con 0 ms en lecturas de Git, limpiar perfiles `pwsh`/PS 5.1 y pasar a `bloqueo`.
  · prioridad: alta · urgencia: normal

- [ ] `15CA-4` — **Cerrar bypass en agentes (`PreToolUse`) y activar Git hooks globales acotados al área (`core.hooksPath`).**
  `sentinela guardia hook-claude` con parser consciente de comillas en `~/.claude/settings.json` y `.claude-deepseek` (sin OpenCode) y `sentinela hook install --global` (`pre-commit` validado + `pre-push` sello) acotado a `area-trabajo`.
  · prioridad: alta · urgencia: normal · depende-de: 15CA-3

- [ ] `15CA-5` — **Reinstalar binarios, simplificar skill `coolify-manager`, sincronizar `AGENTS*.md` y cerrar el plan.**
  `clippy`/`test`/`check --all` en 0, build Linux+Windows, verificación E2E completa, invocación directa `coolify-manager <cmd>` en su skill y archivo del plan.
  · prioridad: media · urgencia: normal · depende-de: 15CA-2, 15CA-4

## Bloqueos

- La VPS 89 está fuera de servicio desde el 2026-12-14; el taller vive en la principal (66).
  No se reabre sin decisión de la usuaria.
- El respaldo de datos de la 89 no se puede hacer (fuera de servicio).

## Planes activos

- `Agente/planes/plan-consolidacion-sentinela-2026-12-15.md` — `15CA-1`..`15CA-5` — `.sentinelaignore`, `check --todos` (1 SSH), limpieza de SSH Guard + `guardia` en modo bloqueo y `PreToolUse` + Git hooks globales (manteniendo `coolify-manager` separado).
