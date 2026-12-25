# Roadmap — sentinela

Gate y mando del taller en un solo binario Rust (`beta 0.1.0`). `sentinela` es el gate oficial desde el 2026-12-14; Sentinel, VarSense y `workspace-manager` son legacy sin uso (§7 del área).

## Contexto

- Enrutado: `R:` local en RAM → 66 caliente → Colab Pro (`colab-1..2`, 8 vCPU/50 GiB) → `freestyle-1` → `instabox-1`; `--release`, `--ignored`, target frío y `xwin` van al pool. `run --colab-gpu` usa `colab-gpu` (`taller-gpu`, T4) como canal explícito.
- Mando: `sentinela cargo`, `run --colab|--colab-gpu`, `colab up|status|stop|limpiar`, `ruta`, `cola`, `uso --motores`.
- Gate: sello en 66 (`check`, `test`, `close`); etapas sin BD pueden desbordar al pool (SG-90); suites completas, BD y `cm-heavy` solo en 66. La 89 está fuera de servicio.
- Deploys Rust: `coolify-manager deploy-service --image` (Sengi + GHCR).
- Historial y evidencias: `Agente/documentacion/auditorias/` y `Agente/completados/tareas-YYYY-MM-DD.md`; planes archivados en `Agente/planes/completados/`.

## Siguiente bloque

- (ninguno)

## Pendientes

- (ninguno)

## Bloqueos

- La VPS 89 está fuera de servicio desde el 2026-12-14; no se reabre sin decisión de la usuaria.
- `SG-142` P2 (ensamblar el build web en remoto) pendiente de decisión de la usuaria; el commit `a70f070` de `plugin-base` sigue local por WIP ajeno.
- `SG-130` residual P3: quedan WANDORI-OS, PROYECTO TASKS, templates glory y perfiles/duplicados; desbloqueo por cada sesión dueña.

## Planes activos

- (ninguno)
