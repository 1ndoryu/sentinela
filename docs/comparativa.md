# Comparativa con otras herramientas

Qué mide `sentinela` frente a otras herramientas, cómo se mide y qué no se puede concluir.
La metodología se fijó en `SG-201`; las cifras se publicaron en `SG-197` (hito de contraste,
2026-12-28) y se re-midieron en cada hito de contraste hasta `H212` (2027-01-02; ver `## Estado`).

## Qué se compara (y qué no)

`scripts/bench/bench_competidores.py` mide cuatro cosas sobre un corpus congelado
(`scripts/bench/fixtures/corpus`) y un A/B de agente que vive en `glory-harness`:

| Código | Qué mide | Contra qué | Unidad |
|---|---|---|---|
| `C1` | Latencia de un análisis completo del corpus | `ast-grep`, `ruff`, `oxlint`, `biome`, `opengrep`, `semgrep` | ms (mediana de 3) |
| `C2` | Hallazgos sobre el mismo corpus | las mismas herramientas | nº de hallazgos |
| `C3` | Tamaño de la salida JSON | las mismas herramientas | bytes |
| `C4` | Latencia de la guardia ante un comando peligroso (`cargo build`) | `CC Safety Net`, `agent-damage-control` | ms (mediana de 10) |
| `C5` | A/B de un agente con `sentinela` opt-in ON frente a OFF | `glory-harness` | pass@1, tokens, llamadas, segundos |

**Lo que no se compara:** la calidad de las reglas más allá del corpus (cada herramienta tiene su
catálogo y su criterio), la cobertura de lenguajes, la facilidad de instalación, el coste de
mantener las reglas ni el rendimiento con proyectos grandes. `C2` cuenta hallazgos, no aciertos:
un número mayor no es mejor por sí mismo. `C1` mide el proceso completo (arranque incluido) en un
portátil Windows con las herramientas instaladas en local, no en un servidor dedicado.

## Metodología

Reglas fijadas antes de medir; si una medición las incumple, no se publica como resultado.

1. **Pre-registro.** El corpus, las tareas, las métricas y el veredicto esperado se escriben
   antes de correr el bench. Cambiar el corpus o la métrica después de ver los números obliga a
   declararlo como exploración, no como confirmación.
2. **Holdout.** Cuando el conjunto de tareas lo permita, una parte no se toca hasta el hito; si
   el conjunto es demasiado pequeño (6 tareas), se declara que no hay holdout y el resultado se
   marca como exploratorio.
3. **Grading independiente.** El resultado de una tarea lo decide el `grade` de la tarea
   (`glory-harness`), no el modelo ni `sentinela`. El agente no puede aprobar su propio trabajo.
4. **Aislar el timing.** Las latencias (`C1`, `C4`) se miden con el corpus copiado a un
   directorio temporal, con la misma máquina y el mismo binario para todos los competidores; se
   reporta la mediana de 3 (10 en `C4`) y no el mejor caso.
5. **Coste y tokens.** `C5` publica tokens de prompt, de compleción y de caché, llamadas,
   herramientas y segundos, con el delta y el ratio ON/OFF de cada uno. Una mejora de pass@1 que
   sube el coste no es una mejora gratis: se publica con su coste al lado.
6. **Ganancias y pérdidas por tarea.** No basta la media: `ganancias_perdidas` lista las tareas
   que pasan con `sentinela` y fallaban sin él (ganancias) y las que fallan con `sentinela` y
   pasaban sin él (pérdidas), con el neto. Si el JSON de origen no trae detalle por tarea, el
   campo queda en `null` y solo se publica el neto de agregados (`on.pasan - off.pasan`).
7. **Perfiles por modelo.** Cada A/B se publica como un perfil propio (modelo, proveedor, nivel
   de razonamiento, fecha, tareas): el mismo `sentinela` puede ganar con un modelo y perder con
   otro, y promediarlos esconde la regresión.
8. **Publicar nulos y regresiones.** Un empate, un resultado nulo o una regresión se publican
   igual que una mejora, con el mismo tamaño y en la misma tabla. El veredicto (`mejora`,
   `empate`, `regresion`, `sin-datos`) sale del neto de pass@1, no de la narrativa.
9. **Una repetición no es una conclusión.** El A/B de `C5` es a 1 repetición por tarea: sirve
   para detectar señales, no para afirmar superioridad. Cualquier afirmación pública se limita a
   lo medido, con el tamaño de muestra al lado.

## Cómo se recogen los datos

`scripts/bench/bench_competidores.py` escribe un JSON con:

- `C1_*`, `C2_*`, `C3_*`, `C4_*`: latencia, código de salida, bytes y hallazgos por herramienta;
  una herramienta ausente se informa como `{"ausente": ruta}` y no se inventa su número.
- `C5_glory_harness`: el perfil principal (`ab_sentinela`) con `off`, `on`, `ganancias_perdidas`,
  `neto`, `veredicto` y `coste` (delta y ratio ON/OFF de pass@1, tokens, llamadas y tiempo).
- `C5_perfiles`: todos los perfiles A/B de `bench_v2` (`ab_sentinela*`), cada uno con su modelo,
  proveedor, razonamiento, veredicto y coste.
- `perfil_corrida`: fecha, host, plataforma, CPU, versión de `sentinela`, commit y `carga` (CPU ocupada % en
  Windows o carga media, y procesos vivos) con que se midió.
- `comparacion_baseline`: delta contra `scripts/bench/baseline_competidores.json`.

Las pruebas de las funciones de comparación viven en `scripts/bench/pruebas_bench_competidores.py`
(`python3 scripts/bench/pruebas_bench_competidores.py`, sin herramientas externas).

## Resultados

### C1..C4 — medición 2026-12-28 (V110)

Cinco corridas de `bench_competidores.py` el 2026-12-28 (portátil `Wan`, Windows 11 10.0.26300, 8 CPU, `sentinela 0.1.0`, commit `f22d5d9`; `ast-grep` 0.51.4, `ruff` 0.17.8, `oxlint` 1.99.0, `biome` 2.6.12, `opengrep` 1.30.0, `semgrep` 1.190.0, `CC Safety Net` 2.12.1, `agent-damage-control` `5de34ee`, Node v24.13.0), mediana de 5 corridas y rango entre corridas (mediana de 3 en `C1..C3`, 10 en `C4`); máquina compartida (20–46 % de 8 CPU), así que diferencias < ~2× entre las herramientas rápidas no son concluyentes. `C1` ms: `sentinela` 81,2 (44,3–122,5); `ast-grep` 51,3 (39,2–81,7); `ruff` 50,9 (32,4–163,9); `oxlint` 176,5 (139,5–439,6); `biome` 149,7 (127,3–186,5); `opengrep` 18 034,2 (11 628,9–35 144,3); `semgrep` 8 551,6 (7 171,6–15 388,5). `C4` ms: `sentinela guardia` 31,6 (13,2–414,2); `CC Safety Net` 231,4 (116,2–1 584,3); `agent-damage-control` 417,2 (174,6–779,0). `C2`/`C3` (idénticos en todas las mediciones): `sentinela` 8/2 487 B; `ast-grep` 5/8 029; `ruff` 1/794; `oxlint` 1/695; `biome` 3/1 083; `opengrep` 2/4 766; `semgrep` 2/5 001. `sentinela` queda ~1,6× por detrás de `ast-grep`/`ruff` (rangos solapados), por delante de `oxlint`/`biome` y ~100–220× por delante de `opengrep`/`semgrep`; la guardia es la más rápida en las cinco corridas. Frente a la línea base `V55` (2026-12-27: `sentinela` 78,3; `ast-grep` 31,5; `ruff` 32,3; `oxlint` 139,3; `biome` 114,5; `opengrep` 12 143,7; `semgrep` 7 324,8; guardia 16,4; `CC Safety Net` 399,2; `agent-damage-control` 165,7) las diferencias son carga de la máquina. `scripts/bench/baseline_competidores.json` guarda esta medición como referencia publicada (cinco medianas por herramienta en `corridas_ms`).

### C1..C4 — medición 2026-12-29 (H118)

Cinco corridas el 2026-12-29 (`sentinela 1.0.0`, commit `a982d5b`; mismas versiones de herramientas; máquina menos cargada que el 28: todas bajan ~25–50 % y el orden no cambia). `C1` ms: `sentinela` 54,9 (53,3–87,3); `ast-grep` 34,9 (22,6–53,5); `ruff` 34,6 (25,2–45,7); `oxlint` 117,6 (90,1–668,8); `biome` 162,7 (101,0–646,7); `opengrep` 13 577,7 (9 610,2–26 066,8); `semgrep` 7 227,3 (6 126,9–9 394,3). `C4` ms: `sentinela guardia` 16,2 (13,8–27,5); `CC Safety Net` 135,5 (115,4–174,0); `agent-damage-control` 258,4 (166,9–414,4). `sentinela` ~1,6× por detrás de `ast-grep`/`ruff`, por delante de `oxlint`/`biome` y ~130–250× por delante de `opengrep`/`semgrep`; la guardia sigue siendo la más rápida. Baseline sin cambios (`V110`).

### C1..C4 — medición 2026-12-29 (H126)

Cinco corridas el 2026-12-29 (`sentinela 1.0.0`, commit `16e58ab`; máquina compartida con 383 procesos, `Capy` y `mutagen` activos). `C1` ms: `sentinela` 108,4 (102,2–135,1); `ast-grep` 24,5 (23,4–30,0); `ruff` 26,5 (24,5–32,9); `oxlint` 119,6 (104,1–159,4); `biome` 117,8 (109,7–194,2); `opengrep` 11 083,8 (9 734,3–11 804,6); `semgrep` 7 547,1 (6 456,9–8 421,3). `C4` ms: `sentinela guardia` 15,1 (14,9–35,5); `CC Safety Net` 128,3 (114,9–874,1); `agent-damage-control` 169,4 (164,5–328,9). **Regresión medida:** `sentinela` sube de 54,9 a 108,4 ms (~2×); causa: `aviso_estado_repo` en `check` (`SG-210c`, `V120`), 3 spawns `git` (~48 ms) aunque la raíz no sea un repo. Tarea `SG-218`, **corregida en V127** (`c1ab03a`: `en_repo_git` mira `.git` sin lanzar `git`): `C1` 63,3 ms en el bench. Baseline sin cambios (`V110`).

### C1..C4 — medición 2026-12-30 (H134)

Cinco corridas el 2026-12-30 (`sentinela 1.0.0` con el arreglo de `SG-218`, commit `49377fe`; mismas versiones; la máquina más cargada que en `H126`). `C1` ms: `sentinela` 164,2 (80,0–384,7); `ast-grep` 52,3 (29,9–404,9); `ruff` 185,7 (57,1–761,3); `oxlint` 424,5 (234,1–1 796,5); `biome` 355,0 (212,8–3 045,7); `opengrep` 28 163,4 (23 569,0–31 875,4); `semgrep` 13 265,6 (7 843,4–21 265,3). `C4` ms: `sentinela guardia` 17,9 (17,5–63,0); `CC Safety Net` 221,5 (130,1–324,5); `agent-damage-control` 390,8 (198,4–689,5). `C2` y `C3` no cambian (`sentinela` 8 hallazgos y 2 487 B). `C1` y `C4` suben por carga del portátil (2–5× en la primera corrida), no por el código: el mínimo de `sentinela` (80,0 ms) es menor que el de `H126` (102,2 ms) y el orden se mantiene (guardia ~12× y ~22× más rápida). `ruff` (185,7 ms) queda por encima de `sentinela` solo aquí (rangos solapados; en `H126` era 4× más rápida). Baseline sin cambios (`V110`). Investigación: `opengrep` 1.30.0 (LGPL-2.1), tarea `SG-219` (SARIF 2.1.0).

### C1..C4 — medición 2026-12-30 (H141)

Cinco corridas el 2026-12-30 (`sentinela 1.0.0`, commit `5d6ff38`; mismas versiones; máquina menos cargada que en `H134`: todas bajan 2–3× y el orden no cambia). `C1` ms: `sentinela` 77,4 (68,1–100,7); `ast-grep` 28,0 (25,3–43,0); `ruff` 32,6 (31,6–162,3); `oxlint` 134,3 (121,9–1 248,9); `biome` 132,5 (129,2–839,6); `opengrep` 16 081,5 (14 832,4–21 504,6); `semgrep` 8 859,5 (8 313,9–18 890,6). `C4` ms: `sentinela guardia` 39,1 (16,0–145,8); `CC Safety Net` 235,1 (144,6–437,1); `agent-damage-control` 269,1 (194,6–473,9). `sentinela` (77,4 ms) queda ~2,4–2,8× por detrás de `ast-grep` (28,0) y `ruff` (32,6), por delante de `oxlint` y `biome` y ~100–200× por delante de `opengrep`/`semgrep`; la guardia (39,1 ms, mínimo 16,0) ~6× y ~7× más rápida. `C2` y `C3` no cambian. `bench-v1` ×2 (bajo carga / más limpia): L1 110,2/17,7 ms; L2 534,7/87,7; L3 vivo 31,9/13,2 s rc=1; L4 2 916,1/524,9 ms rc=1; L5 1 572,0/409,5 ms rc=0 (`rc=1` por `tuneles` heredados). Investigación: `ruff` 0.17.8 (MIT; 980 reglas); sin tareas derivadas.

### C1..C4 — medición 2026-12-30 (H147)

Cinco corridas el 2026-12-30 (`sentinela 1.0.0`, commit `34576eb`; mismas versiones de
herramientas; CPU ocupada 60,2–91,8 %, 367–380 procesos: la más cargada de los hitos). `C1` ms:
`sentinela` 119,8 (105,4–151,0); `ast-grep` 45,6 (41,3–54,9); `ruff` 52,1 (48,3–60,4); `oxlint`
215,2 (193,9–899,3); `biome` 625,4 (212,0–820,7); `opengrep` 26 543,9 (22 730,0–34 614,4);
`semgrep` 15 815,9 (10 282,2–25 287,8). `C4` ms: `sentinela guardia` 29,9 (27,6–77,8);
`CC Safety Net` 243,7 (227,0–253,8); `agent-damage-control` 352,3 (348,4–384,0). `C2`:
`sentinela` 9 (`codigo-incompleto` en `python_slop.py`, reglas Python de V142), `ast-grep` 5, `ruff` 1, `oxlint`
1, `biome` 3, `opengrep` 2, `semgrep` 2; `C3`: 2 699/8 029/794/695/1 084–1 085/4 766/4 928–4 997.
`sentinela` queda ~2,3–2,6× por detrás de `ast-grep`/`ruff`, por delante de `oxlint`/`biome` y
~130–220× por delante de `opengrep`/`semgrep`; la guardia sigue siendo ~8× y ~12× más rápida.
`bench-v1` ×2: `L1` 26,6/28,1 ms; `L2` 102,8/293,1; `L3` vivo 12 925,4/12 208,2 rc=1; `L3` caché
9 247,4/8 418,6 rc=1; `L4` 1 638,0/627,4; `L5` 609,6/548,4 rc=0 (`rc=1` por `tuneles` y
`colab_sesiones`). Investigación: `oxlint` 1.99.0 (MIT; 889 reglas) y
`biome` 2.6.12 (MIT OR Apache-2.0; 903 reglas, `--write` seguro frente a
`--write --unsafe`); 3 hipótesis en §4 del bucle.

### C1..C4 — mediciones H153..H212 (2026-12-31..2027-01-02)

Cinco corridas de `bench_competidores.py` por hito. Set: `opengrep` 2.3.0 y `oxlint` 1.100.0 desde `V193` (`H192`) y `cc-safety-net` 2.15.0 desde `H198`; resto sin cambios desde `H147` (`ast-grep` 0.51.4, `ruff` 0.17.8, `biome` 2.6.12, `semgrep` 1.190.0, `agent-damage-control` `5de34ee`).

| Hito | Fecha | CPU % | `C1` ms | `C4` ms |
|---|---|---:|---:|---:|
| `H153` | 2026-12-31 | 93–100 | 259,5 | 85,8 |
| `H159` | 2026-12-31 | — | 104,6 | 17,1 |
| `H168` | 2026-12-31 | 58–88 | 140,1 | 31,5 |
| `H174` | 2026-12-31 | 70,5–85,4 | 99,3 | 28,5 |
| `H180` | 2027-01-01 | 94,5–99,8 | 121,6 | 39,1 |
| `H186` | 2027-01-01 | 62–93 | 176,6 | 50,2 |
| `H192` | 2027-01-01 | ~74 | 80,1 | 18,1 |
| `H198` | 2027-01-01 | 72–95 | 76,3 | 51,2 |
| `H203` | 2027-01-02 | 86,8–99,8 | 183,2 | 55,0 |
| `H212` | 2027-01-02 | 56,5–90,1 | 101,3 | 26,9 |

`H153` (CPU 93–100 %): `C1` 259,5 ms frente a `ast-grep` 143,7, `ruff` 204,6, `oxlint` 1 836 y `biome` 1 401; `C4` 85,8 frente a 483,8 y 744,8. `H159` (bajo carga): `C1` 104,6 frente a `ast-grep` 37,3, `ruff` 49,1, `oxlint` 188,0, `biome` 390,8, `opengrep` 26 563,8 y `semgrep` 12 247,6; `C4` 17,1 frente a 148,9 y 225,4. `C2` y `C3` pasan de 9/2 699 B (`H147`) a 11/3 289 B (`H153`), 11/3 272 B (`H159`) y 11/3 301 B (`H180` en adelante): reglas Python y TS de `V148`–`V152`.

`H203` (commit `83c4a47`; mediana y rango): `C1` ms `sentinela` 183,2 (80,3–238,0); `ast-grep` 100,7 (39,2–120,3); `ruff` 141,4 (42,5–161,3); `oxlint` 133,3 (44,5–167,6); `biome` 673,2 (178,6–681,3); `opengrep` 4 758,2 (4 483,0–5 034,0); `semgrep` 17 625,8 (10 492,7–19 036,3). `C4` ms: `sentinela guardia` 55,0 (40,6–78,4); `CC Safety Net` 2.15.0 488,6 (212,2–820,7); `agent-damage-control` 455,0 (345,5–722,7). `C2`: `sentinela` 11, `ast-grep` 5, `biome` 3, `opengrep` 2, `semgrep` 2 y 1 de `ruff`/`oxlint`. `C3`: 3 301/8 029/794/694–695/1 083–1 086/4 775/4 990–5 001. `H198` (`C1` 76,3; `C4` 51,2) es la más limpia del tramo; `H203` cayó con el portátil más cargado (CPU 86,8–99,8 %) y `V199`–`V202` no tocaron `check`.

`H212` (commit `f37069d`; mediana y rango, set completo restaurado en `V211`): `C1` ms `sentinela` 101,3 (86,6–232,8); `ast-grep` 58,5 (40,7–104,4); `ruff` 52,1 (42,2–170,3); `oxlint` 39,7 (33,8–100,6); `biome` 129,2 (80,0–193,8); `opengrep` 4 400,2 (3 478,9–5 418,3); `semgrep` 17 535,0 (10 895,5–23 341,2). `C4` ms: `sentinela guardia` 26,9 (25,0–239,9); `CC Safety Net` 2.15.0 175,3 (149,6–1 237,0); `agent-damage-control` 250,1 (208,8–715,0). `C2`: `sentinela` 11, `ast-grep` 5, `biome` 3, `opengrep` 2, `semgrep` 2 y 1 de `ruff`/`oxlint`. `C3`: 3 301/8 029/794/695/1 083/4 775/5 002. `H212` recupera la comparación con los 8 competidores tras `H203` (en `H208` el set local faltaba): `C2`/`C3` intactos y `C1`/`C4` en el rango de `H198` (CPU 56,5–90,1 %).

### C5 — A/B por perfil de modelo

Datos de `glory-harness/scripts/bench/datos/glory_harness.json` (2026-12-27, 6 tareas, 1
repetición por tarea), releído sin cambios en cada hito hasta `H212`. Sin detalle por tarea en el JSON de
origen: `ganancias_perdidas` es `null` y el neto es la diferencia de agregados.

| Perfil | Modelo | Razonamiento | OFF | ON | Neto | Veredicto | Tokens prompt ON/OFF | Llamadas ON/OFF |
|---|---|---|---:|---:|---:|---|---:|---:|
| `ab_sentinela` | `deepseek-v4-flash` (deepseek) | medium | 3/6 | 5/6 | +2 | mejora | 1 197 546 / 1 848 977 (−35 %) | 139 / 229 |
| `ab_sentinela_v42` | `hy4-flash` (opencode-go) | none | 3/6 | 2/6 | −1 | regresión | 1 145 939 / 816 971 (+40 %) | 134 / 100 |

## Resultados nulos y regresiones

- **Regresión (`ab_sentinela_v42`, `hy4-flash`):** con `sentinela` ON el agente pasa 2/6 frente a
  3/6 sin él, gasta 40 % más de tokens de prompt y hace 34 llamadas más. Es el mismo binario que
  mejora con `deepseek-v4-flash`: el efecto depende del modelo y no se puede presentar como una
  mejora general.
- **Nulo:** `SG-197` releyó el JSON de `glory-harness` el 2026-12-28 y sigue sin detalle por
  tarea: `ganancias_perdidas` queda en `null` y el neto publicado es de agregados
  (`on.pasan - off.pasan`).
- **Sin datos:** `C5` a 1 repetición por tarea no permite intervalo de confianza; cualquier
  diferencia de ±1 tarea es ruido.

## Límites

- El preprint de Modulator que motivó esta metodología (no revisado por pares, 28 tareas, 3
  ejecuciones por tarea) se cita como señal, no como verdad establecida.
- El corpus de `C1..C4` es pequeño y congelado: mide latencia y tamaño de salida, no precisión.
- `C5` mide un agente con un modelo concreto en un harness concreto (`glory-harness`); no
  extrapola a otros modelos, harnesses ni tareas.
- Las cifras de `C1..C4` son de un portátil Windows compartido con otros procesos (20–46 % de
  8 CPU en las muestras): la variación entre corridas es alta y se publica el rango. No son
  cifras de un servidor dedicado ni de `dev66`, que no tiene estas herramientas instaladas.

## Cómo reproducir

```bash
python3 scripts/bench/pruebas_bench_competidores.py
python3 scripts/bench/bench_competidores.py --out /tmp/bench.json
python3 scripts/bench/bench_v1.py --sin-l6 --out /tmp/bench-v1.json
```

En Windows, `python` en lugar de `python3`. `--bin`, `--tools`, `--node-tools`, `--oxlint`,
`--opengrep`, `--ruff`, `--semgrep`, `--agent-damage-control`, `--glory-json`, `--baseline` y `--raiz`
cambian las rutas; por defecto, las del portátil (`C:/tmp/bench-tools*`). `--oxlint` y
`--opengrep` usan el binario oficial de la release (si falta, el shim de `node_modules/.bin`) y la
versión de `cc-safety-net` sale de su `package.json`. `--semgrep` acepta el ejecutable o
un wrapper `.py` (se invoca con el intérprete actual). `bench_v1.py --sin-l6` omite `L6`
(`up --sin-bd`), que toca el taller. Cada escenario de `bench_v1.py` lleva `carga` (CPU ocupada % entre
el inicio y el fin de sus repeticiones, y procesos vivos) para leer la varianza entre corridas (H134).

## Estado

- `SG-201` (esta metodología) y `SG-197` (primera medición, 2026-12-28): hechos — `bench_competidores.py` publica ganancias/pérdidas, coste/tokens y perfiles por modelo; `baseline_competidores.json` actualizado; esta página enlazada desde `README.md` y `README.en.md`.
- `H118`..`H212` (2026-12-29..2027-01-02): `C1..C4` re-medidos en cada hito (5 corridas; tabla de `H153`..`H212` arriba) e investigaciones de cada competidor (`H118`..`H212`: `ast-grep`, `agent-damage-control`, `opengrep`, `ruff`, `oxlint`, `biome`, `CC Safety Net` y autofix seguro); baseline sin cambios (`V110`). `H208` (2027-01-02) midió sin competidores (set local ausente, repuesto en `V211`). Última: `H212` (2027-01-02), `C1` 101,3 ms, `C4` 26,9 ms, `C2` 11, `C3` 3 301 B; `C5` sin cambios (`ab_sentinela` 3/6 → 5/6; `ab_sentinela_v42` 3/6 → 2/6).
