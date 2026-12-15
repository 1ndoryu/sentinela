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

- [ ] `15CA-2` — **Añadir `sentinela check --todos` con tabla y `--json` sobre todos los proyectos activos.**
  Incluir `sentinela` en el registro activo, delegar `--all` a la 66 y emitir `Proyecto | Hallazgos | Reglas principales | Tiempo` + total.
  · prioridad: alta · urgencia: normal · depende-de: 15CA-1

- [ ] `15CA-3` — **Retirar doble SSH Guard de PowerShell y activar `sentinela guardia` en modo `bloqueo`.**
  Ampliar `guardia.rs` (`ssh`/`scp`/`sftp`, `pnpm`, Git destructivo, legacy), crear `scripts/guardia.ps1`, limpiar perfiles `pwsh`/PS 5.1 y pasar a `bloqueo`.
  · prioridad: alta · urgencia: normal

- [ ] `15CA-4` — **Cerrar bypass en agentes (`PreToolUse`) y activar Git hooks globales (`core.hooksPath`).**
  `sentinela hook install --global` (`pre-commit` privacidad + `pre-push` sello) y `sentinela guardia hook-claude` en `~/.claude/settings.json` y `.claude-deepseek`.
  · prioridad: alta · urgencia: normal · depende-de: 15CA-3

- [ ] `15CA-5` — **Añadir fachada `sentinela prod` sobre `coolify-manager-rs` sin reescribirlo.**
  Despacho transparente a `coolify-manager.exe`, clasificación fail-closed lectura/escritura (`--autorizado`), lock `prod`, auditoría y redirección en `guardia`.
  · prioridad: media · urgencia: normal · depende-de: 15CA-3

- [ ] `15CA-6` — **Reinstalar binarios, sincronizar `AGENTS*.md`/skills y cerrar el plan de consolidación.**
  `clippy`/`test`/`check --all` en 0, build Linux+Windows, verificación E2E completa y archivo del plan.
  · prioridad: media · urgencia: normal · depende-de: 15CA-2, 15CA-4, 15CA-5

## Bloqueos

- La VPS 89 está fuera de servicio desde el 2026-12-14; el taller vive en la principal (66).
  No se reabre sin decisión de la usuaria.
- El respaldo de datos de la 89 no se puede hacer (fuera de servicio).

## Planes activos

- `Agente/planes/plan-consolidacion-sentinela-2026-12-15.md` — `15CA-1`..`15CA-6` — `.sentinelaignore`, `check --todos`, limpieza de SSH Guard + `guardia` en modo bloqueo, `PreToolUse` + Git hooks globales y fachada `sentinela prod` sobre `coolify-manager-rs`.
