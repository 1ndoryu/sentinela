# Roadmap — sentinela

**Objetivo.** Consolidar `sentinela` (`1.0.0` publicado 2026-12-29) sobre **dos pilares de igual prioridad**:
1. **Acelerador del taller (velocidad diaria):** eliminar esperas largas al compilar, probar, levantar o correr cargas pesadas (`R:` local → 66 caliente → pool Colab CPU/GPU, Freestyle e Instabox sin colas muertas ni fugas de cuota), conservando `~/.config/sentinela/config.toml`.
2. **Gate anti-AI-slop y guardrail open-source (`MIT OR Apache-2.0`) integrado en `glory-harness`:** capa pública cero-config y sin hardcodeos, contrastada contra alternativas abiertas (`C1..C5`) y embebida configurable en `glory-harness` para terminar tareas más rápido y sin AI slop.

**Decisiones fijadas (2026-12-25):**
- **Producto open-source sin competir como SaaS genérico:** dos capas: **pública por defecto** (`sentinela-core` + `sentinela-alcance` + `guardia` portátil + CLI base, sin config privada) y **`[taller]` opt-in** (todo lo actual sigue igual cuando `[taller]` está en `config.toml`).
- **Integración dual con `glory-harness`:** CLI/hooks universal (`PreToolUse`/`PostToolUse`/JSON compacto) para cualquier harness **y** crate `sentinela-core` (más `guardia` portátil) embebido en memoria (`< 5 ms`, sin subproceso), **100 % configurable**, `MIT OR Apache-2.0`.

**Orden.** 1) `V0` fijada en [`Agente/documentacion/bucle-sentinela-2026-12-25.md`](Agente/documentacion/bucle-sentinela-2026-12-25.md) (baseline). 2) **Bucle de mejora continua (`V<N>`, skill `bucle-mejora`)** rotando entre salud del taller, desacoplo open-source, benchmarks frente a competidores e integración en `glory-harness`, respaldado por `auditar-flujo-taller`, hasta cumplir los umbrales `v1.0`.

**Reglas de medida (todo medible, barato y verificado en binario real):**
- **Fuente única de verdad:** binario real instalado en portátil (`~/bin/sentinela.exe`) y en `dev66` (`~/.local/bin/sentinela`) vía `sentinela self-install` (sha256 verificado), más el perfil público sin config de taller.
- **Invariante de no-rotura del taller:** ningún cambio de portabilidad, desacoplo o licencia puede romper `~/.config/sentinela/config.toml`, los subcomandos del taller (`up`, `stop`, `cargo`, `run`, `colab`, `ram`, `self-install`, `docs-sync`, `doctor`, `ruta`, `cola`) ni los hooks/guardia.
- **`canario-v1` (tres niveles):** local-taller (`<= 45 s`, toda vuelta de código): `sentinela cargo test <filtro>` + `doctor` + `ruta` + `config doctor` + `problemas --proyecto sentinela` + `guardia comprobar` (bloqueos `75`, pasos `0`); local-público (`<= 15 s`, al tocar `core`/`alcance`/`cli`/`guardia`): `check`, `reglas` y `guardia comprobar` en repo temporal sin config de taller; remoto (`<= 90 s`, `<= 0,1 CU`, solo `overflow`/`colab`/`run`/`up`): 1 smoke en `colab-1`/`colab-gpu` con `sha256`.
- **`bench-vK` + `bench-competidores` (hito cada 5–8 vueltas):** `bench-v1` (`L1..L6`, `T1..T5`, suite, `check --all`, `docs-sync`) y `C1..C5` frente a `ast-grep`, `oxlint`/`biome`, `ruff`, `opengrep` y `CC Safety Net`/`agent-damage-control`, más A/B en `glory-harness` (ON vs OFF). Casos congelados no se editan; al saturar se promueve `bench-v(K+1)` con poda.
- **Presupuesto y filtro anti-hinchazón:** `<= 0,2 CU` por vuelta corta; solo dependencias MIT/Apache-2.0/BSD/ISC; prohibido hardcodeos en `core`/`alcance`/`cli`, romper la config del taller, empeorar `> 10 %` latencia o tokens, escribir fuera de `R:`/`C:\tmp`, falsos bloqueos de la guardia u ornamentación solo humana.

**Bucle de trabajo (dos velocidades, skill `bucle-mejora` + `bucles-paralelos`).** Vueltas acotadas en [`Agente/documentacion/bucle-sentinela-2026-12-25.md`](Agente/documentacion/bucle-sentinela-2026-12-25.md), sin backlog inflado; cada vuelta de código cierra con commit, `push`, `self-install` (si aplica) y `sentinela close "sentinela" --tarea V<N>`. **WIP autónomo:** `roadmap.md`/`Agente/**` sucios no bloquean; WIP de código `> 2 h` se adopta o pasa a `rescate/<tema>`; `< 2 h` se resuelve con `git worktree` en `C:\tmp\wt-*` o rotando de eje:
- **Vuelta corta (`V<N>`, 1 foco, 1–2 cambios acotados):**
  1. **Decidir eje (`bucle-mejora` + `## Pendientes` + balance de pilares):** bloqueos/esperas críticas, corrupción o fuga de cuota → anti-monocultivo (máx. 2 seguidas por eje) → **tareas accionables de `## Pendientes` por delante de §4**, cerrando su ID en la vuelta → **balance cada 4 vueltas** → rotar entre los 6 ejes de §2 de la bitácora.
  2. **Hipótesis y filtro anti-hinchazón:** evidencia (`archivo:línea`, log o cifra), delta esperado, no-rotura del taller y reversión antes de editar.
  3. **Implementar y pasar `canario-v1`:** test reproductor + `sentinela check` de lo tocado + canario local (taller y público si aplica; remoto solo si toca transporte/pool).
  4. **Verificar impacto:** re-medir antes → después; si no mejora o rompe, revertir o ajustar.
  5. **Cerrar y afinar:** commit y deltas en la bitácora (compactar al superar ~35 vueltas), `push` a `origin/main` y fallo real nuevo a `bench-v(K+1)`.
- **Hito de contraste (cada 5–8 vueltas; vencido → obligatorio; último: H192 en V192):** `bench-vK` + `C1..C5` + `auditar-flujo-taller` + muestreo de AI slop (A/B `glory-harness` ON vs OFF, logs, commits recientes); evolución de `bench-v(K+1)` (técnicas abiertas con licencia compatible, poda de casos saturados); revisión estructural (suite completa, `check --all`, `problemas --proyecto sentinela`, hardcodeos, `Cargo.lock`, sincronía portátil ↔ `dev66`); tabla de umbrales `v1.0` en la bitácora.
- **Auto-auditoría periódica (`A<M>`, `bucle-mejora` Paso E):** **`A1` en `V184`** (`auto-auditoria-a1-2027-01-01.md`) y **`A2` en `V194`** (`auto-auditoria-a2-2027-01-01.md`: bitácora 16.443 → 13.900 y `comparativa.md` 17.676 → 17.127; §4 `DOCTOR-TTL`, `STATUS-PROBES`, `PROBLEMAS-AVISOS`), y luego cada **10–12 vueltas** (próxima `A3` ~`V204`–`V206`, puerta dura `V209`), sin tocar código: releer en fresco `bucle-mejora/SKILL.md` (Modo 3 `#1–#21`), evaluar el impacto real del diff de las últimas 10–15 vueltas y corregir foco/busywork/métricas sin alterar el objetivo; si el objetivo resulta ambiguo o saturado, parar y consultar (o en corrida autónoma aparcar lo confuso en `## Bloqueos` con opciones cerradas y seguir solo en brechas inequívocas de alto impacto).

**Contexto técnico.** Binario único Rust (`crates/sentinela-{core,alcance,infra,taller,cli}`); `sentinela-core` (0 hardcodeos, `MIT OR Apache-2.0`) y `sentinela-alcance` son la base pura embebida en `glory-harness` (`vendor/sentinela-core`); `sentinela-taller`/`infra`/`cli` concentran lo de taller (capa opcional) sin romper `~/.config/sentinela/config.toml`. Enrutado: `R:` local → 66 → Colab Pro (`colab-1..6`, tope `max_activas` 2; GPU opt-in) → `freestyle-1` → `instabox-1`. Historial en `Agente/documentacion/auditorias/` y `Agente/completados/`.

## Siguiente bloque

- **Siguiente (`V200+`):** `policy.json` tighten-only (sin demanda); próximo Hito de Contraste `V203` (ventana `V203`–`V206`; puerta dura `V206`); próxima auto-auditoría `A3` ~`V204`–`V206` (puerta dura `V209`). Antes: `V199` cerrada (`RUN-HUERFANO`: `sentinela cola --liberar <PID>` libera el candado del titular huérfano solo con el PID del buzón y cmdline de la cola, TERM→KILL al árbol y confirmación `pedir`/`soltar`; `run` documenta `timeout`; tests `v199` 4 OK; `b053334`, sello `8187233b`); `V198` cerrada (`H198` Hito de Contraste docs-only: `bench-v1` ×2 y competidores ×5 con `cc-safety-net` 2.15.0; `C1` 76,3 ms, `C4` 51,2 ms, `C2 11`, `C3 3 301 B`; `L3` vivo 3,7–3,9 s, `L3` caché 0,11–0,13 s); `V197` cerrada (`PROBLEMAS-AVISOS`: `problemas --todos` lista también los 17 avisos `config-AVISO` de las fichas activas vía `resumen_config` y `doctor` remite a `--todos`; A/B 1,12 → 1,55 s, 8 → 25 líneas, git idéntico; `d965004`, sello `8b1315b3`); `V196` cerrada (`STATUS-PROBES`: `status` global con una ssh por lote y ramas en paralelo; A/B alterno 18,51 → 5,14 s; `48d06e3`+`32ebcbb`, sello `21085464`); `V195` cerrada (`DOCTOR-TTL`: `doctor` con el ssh remoto en paralelo y TTL de 10 min; A/B caché de 2 min 8,60 → 0,17 s, frío 10,07 → 5,51 s; `c4c4a59`, sello `2ca9de59`).
- **Pendiente de Wan (`SG-211` P2):** añadir el plugin Capy `sentinela-guardia` (revisión `/settings/mcp/add/01MB2NYSHHKH0AHWPAH2C0QEJK`, «Only me») y probar el bloqueo en un hilo nuevo; el código, tests y smoke local ya están en `a77f128` + `c39af96`.

## Pendientes

- [ ] `DEPUP-2026-12-31` — **Dependencias de proyecto al hacer up.** WANDORI-OS /task quedó en blanco porque PROYECTO TASKS (su iframe en dev, puerto 14190) estaba parado y nada lo levanta con el host; plan en Agente/planes/plan-dependencias-up-2026-12-31.md. Hecho cuando sentinela up --dev de un host con depende_de levante antes sus dependencias paradas (adoptando las vivas, con probe y aviso visible si fallan; en build no levanta ninguna), WANDORI-OS declare PROYECTO TASKS y se verifique el arranque automático tras stop de la dependencia. · prioridad: alta · urgencia: alta

## Bloqueos

- Retiro de `roadmap.md` del árbol e historial de los repos públicos (como `SG-194`/`SG-195`): requiere respaldo verificado y autorización explícita para `--force-with-lease`.

## Planes activos

- Bucle continuo general en [`Agente/documentacion/bucle-sentinela-2026-12-25.md`](Agente/documentacion/bucle-sentinela-2026-12-25.md) bajo la skill `bucle-mejora`.
- Frente de investigación en [`Agente/documentacion/investigacion/`](Agente/documentacion/investigacion/README.md) — 1 vuelta cada 8 vueltas y en cada hito de contraste.
