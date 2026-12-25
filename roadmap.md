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

- [ ] `SG-157` — **`run --colab-gpu` (T4) y `taller-gpu` con auto-apagado 20 min.** Funcionalidad y pruebas verdes; medido `cuda True`/T4 en 62 s caliente (84,7 s frío), el criterio `< 30 s` no se cumple por el handshake de `colab exec`. Cerrar con la medición real. · prioridad: alta · urgencia: inmediata
- [ ] `SG-162` — **`up` en modo build ejecuta `npm ci` antes del front.** Mover el `npm ci` idempotente por sha256 del lock al inicio de `construir_front_publico`; prueba `sg162_npm_ci_idempotente_por_lock`. · prioridad: media · urgencia: normal
- [ ] `SG-163` — **`run --colab`/`--colab-gpu` corrompe salidas grandes.** Acotar el streaming a `TAM_N`/`FINT` para no duplicar bloques; verificar salida de 32 MB con y sin `--out` (sha256 y `gzip -t`). Evidencia: [NN-0](Agente/documentacion/auditorias/observaciones-colab-nn0-2026-12-25.md). · prioridad: alta · urgencia: alta
- [ ] `SG-164` — **`colab up` con slot GPU ocupado.** Detectar sesión GPU ajena, mostrar dueño/motivo, no crear `taller-gpu` y devolver error claro; prueba `sg164_gpu_ocupada_por_otra_sesion`. · prioridad: media · urgencia: normal
- [ ] `SG-165` — **`run --colab` sirve la capa `ref` sin mencionarla.** Servir `ref` siempre que el proyecto la excluya del sync; prueba `sg165_run_colab_sirve_ref_sin_mencionarla`. · prioridad: media · urgencia: normal

## Bloqueos

- La VPS 89 está fuera de servicio desde el 2026-12-14; no se reabre sin decisión de la usuaria.
- `SG-142` P2 (ensamblar el build web en remoto) pendiente de decisión de la usuaria; el commit `a70f070` de `plugin-base` sigue local por WIP ajeno.
- `SG-130` residual P3: quedan WANDORI-OS, PROYECTO TASKS, templates glory y perfiles/duplicados; desbloqueo por cada sesión dueña.

## Planes activos

- [Plan pendientes del roadmap (2026-12-25)](Agente/planes/plan-pendientes-2026-12-25.md)
