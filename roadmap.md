# Roadmap — sentinela

**Objetivo.** Consolidar `sentinela` (`beta 0.1.0` → `1.0`) como el **acelerador del taller y gate AI-first** (agnóstica, universal, pensada para agentes IA y no para adorno humano): **eliminar las esperas largas** al compilar, probar, levantar o ejecutar comandos (`R:` local → 66 caliente → pool Colab/Freestyle/Instabox sin colas muertas), **eliminar AI slop** elevando la calidad de agentes económicos (análisis rápido, cero falsos positivos, cero bypasses), **ahorrar tokens** con salidas ultra-compactas, y eliminar hardcodeos para que sea fácil de instalar y configurar.

**Orden.** 1) **Fijar `V0`** en [`Agente/documentacion/bucle-sentinela-2026-12-25.md`](Agente/documentacion/bucle-sentinela-2026-12-25.md) (baseline real de latencias, telemetría de logs y batería `guardia comprobar`). 2) **Bucle de mejora continua (`V<N>`, dos velocidades)** guiado por la skill `bucle-mejora` y respaldado en los hitos por `auditar-flujo-taller`, hasta cumplir los umbrales de madurez `v1.0`.

**Reglas de medida (todo medible, barato y verificado en binario real):**
- **Fuente única de verdad:** el binario real instalado en portátil (`~/bin/sentinela.exe`) y en `dev66` (`~/.local/bin/sentinela`) vía `sentinela self-install` (sha256 verificado). Ningún arreglo se declara efectivo sin probarlo en el binario real o con test reproductor.
- **`canario-v1` (dos niveles):**
  - *Nivel local (coste `0`, `<= 45 s`):* `sentinela cargo test <filtro>` de lo tocado + `sentinela doctor` + `sentinela ruta` + `sentinela config doctor` + `sentinela problemas --proyecto sentinela` + batería fija de `sentinela guardia comprobar` (bloqueos `75` y pasos `0`).
  - *Nivel remoto (solo si toca `overflow`/`colab`/`run`/`up`, `<= 90 s`, `<= 0,1 CU`):* 1 smoke controlado en `colab-1` o `colab-gpu` con verificación `sha256`.
- **`bench-vK` (versionado, hito cada 5–8 vueltas):** 6 escenarios reproducibles de latencia (mediana de 3 en release), 5 indicadores de telemetría real y consumo de tokens (logs de 3–7 días + tamaño/verbosidad de stdout de comandos diarios + muestreo de últimos commits de proyectos para cazar AI slop que hoy se escapa), suite completa + `sentinela check --all` y sincronía `docs-sync`. Nunca se editan escenarios congelados; al saturar se promueve `bench-v(K+1)` con regla de poda («entra un caso más discriminante, sale uno saturado»).
- **Presupuesto y filtro anti-hinchazón:** coste `<= 0,2 CU` por vuelta corta; solo dependencias MIT/Apache-2.0/BSD/ISC; prohibido añadir hardcodeos específicos de máquina/proyecto, empeorar `> 10 %` la latencia o la verbosidad en tokens de `ruta`/`doctor`/`check`/`status`/`up`, escribir en SSD del portátil fuera de `R:`/`C:\tmp`, introducir falsos bloqueos en la guardia o añadir ornamentación pensada solo para humanos.

**Bucle de trabajo (dos velocidades, skill `bucle-mejora`).** Avanza por vueltas acotadas registradas en [`Agente/documentacion/bucle-sentinela-2026-12-25.md`](Agente/documentacion/bucle-sentinela-2026-12-25.md), sin backlog inflado; cada vuelta de código cierra con commit, `push`, `self-install` (si afecta operación diaria) y `sentinela close "sentinela" --tarea V<N>`:
- **Vuelta corta (`V<N>`, 1 foco, 1–2 cambios acotados):**
  1. **Decidir eje (árbol `bucle-mejora`):** prioridad a esperas largas/bloqueos del taller, bugs de corrupción o fuga de cuota → regla anti-monocultivo (máx. 2 vueltas seguidas en el mismo eje) → rotar entre `rendimiento-taller`, `fiabilidad-transporte`, `guardia-y-calidad`, `cuota-y-telemetria`, `ergonomia-ia-y-tokens` e `investigacion-y-arquitectura`.
  2. **Hipótesis y filtro anti-hinchazón:** fijar evidencia (`archivo:línea` o línea de log), delta esperado y criterio de reversión antes de editar.
  3. **Implementar y pasar `canario-v1`:** test reproductor + `sentinela check` solo sobre lo tocado + canario local (y remoto solo si toca transporte/pool).
  4. **Verificar impacto:** re-medir antes → después; si no mejora o degrada otro eje, revertir o ajustar antes de cerrar.
  5. **Cerrar y afinar:** registrar commit y deltas en la bitácora (compactando al superar ~35 vueltas), empujar a `origin/main` y añadir a `bench-v(K+1)` cualquier fallo real no cubierto.
- **Hito de contraste (cada 5–8 vueltas acumuladas):**
  1. **Correr `bench-vK` + auditoría real del flujo (`auditar-flujo-taller`) + muestreo de AI slop:** medir latencias y bytes/tokens de salida, cruzar `esperas.log`/`motores.log`/`guardia-bloqueos.log`, revisar uso real (`historial.py`) y auditar los últimos commits de proyectos activos para detectar slop que el gate dejó pasar.
  2. **Investigación y evolución del examen (`bench-v(K+1)`):** revisar herramientas/técnicas abiertas (caching Rust, transporte SSH/tar/zstd, multiplexación, análisis estático rápido) y podar casos saturados del bench.
  3. **Revisión estructural:** suite completa, `sentinela check --all`, `sentinela problemas --proyecto sentinela`, `Cargo.lock` y sincronía portátil ↔ `dev66`.
  4. **Contraste de madurez `v1.0`:** actualizar la tabla de umbrales en [`Agente/documentacion/bucle-sentinela-2026-12-25.md`](Agente/documentacion/bucle-sentinela-2026-12-25.md).

**Contexto técnico.** Binario único Rust (`crates/sentinela-{alcance,cli,core,infra,taller}`); enrutado `R:` local → 66 caliente → Colab Pro (`colab-1..2` CPU, `colab-gpu` T4 explícito) → `freestyle-1` → `instabox-1`; sello en la 66 (etapas sin BD desbordables, SG-90); deploys Rust de producción fuera de `sentinela` (`coolify-manager`). Historial en `Agente/documentacion/auditorias/` y `Agente/completados/`.

## Siguiente bloque

- `V0` — Congelar la línea base real en [`Agente/documentacion/bucle-sentinela-2026-12-25.md`](Agente/documentacion/bucle-sentinela-2026-12-25.md) (latencias `bench-v1`, foto de logs de 7 días y batería `guardia comprobar`) y entrar en vueltas cortas `V1, V2, …` atacando la cola viva (`docs-sync` para todas las skills, tiempo de arranque `taller-gpu`, `Cargo.lock` duplicados).

## Pendientes

- [ ] `V0` — **Congelar línea base del bucle de `sentinela` y script reproducible de `canario-v1`/`bench-v1`.** Medir los 6 escenarios de latencia (mediana de 3), foto de telemetría real (7 días), batería de `sentinela guardia comprobar` y suite completa sobre `HEAD` (`281d250`), rellenando §1 y §3 de `Agente/documentacion/bucle-sentinela-2026-12-25.md`. Hecho cuando `V0` tenga todas las celdas con dato medido y `canario-v1` corra en `<= 45 s` a coste `0`.
  · bitácora: [bucle de sentinela](Agente/documentacion/bucle-sentinela-2026-12-25.md) · prioridad: alta · urgencia: inmediata

## Bloqueos

- La VPS 89 está fuera de servicio desde el 2026-12-14; no se reabre sin decisión de la usuaria.
- `SG-142` P2 (ensamblar el build web en remoto) pendiente de decisión de la usuaria; el commit `a70f070` de `plugin-base` sigue local por WIP ajeno.
- `SG-130` residual P3: quedan WANDORI-OS, PROYECTO TASKS, templates glory y perfiles/duplicados; desbloqueo por cada sesión dueña.

## Planes activos

- (ninguno — avanza por el bucle de [`Agente/documentacion/bucle-sentinela-2026-12-25.md`](Agente/documentacion/bucle-sentinela-2026-12-25.md) bajo la skill `bucle-mejora`)
