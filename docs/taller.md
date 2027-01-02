# El taller de `sentinela`

El taller es la capa opt-in de `sentinela` (feature `taller`, activa por defecto): una máquina
caliente con la réplica del proyecto, una sesión de RAM local opcional en el portátil y un pool
de máquinas efímeras que se usa cuando hace falta más CPU o GPU. El perfil público
(`--no-default-features`) no la necesita; esta guía es para quien quiera operar el taller
completo.

`sentinela` analiza el código con reglas léxicas, clasifica el alcance por `git diff`, sella
los cambios que pasan y opera el taller: compila y prueba por cascada (`R:` local → taller →
pool Colab/Freestyle/Instabox), levanta y para proyectos (`up`/`stop`), mantiene la flota
caliente (`precalentar`) y vigila la cola pesada (`cm-heavy`) para que ningún agente se quede
mudo esperando minutos sin saber por qué.

## 1. Requisitos

- Rust ≥ 1.89 (usa `File::lock` estable).
- Una máquina Linux para el taller con clave SSH y alias configurado (nunca `root` por defecto;
  el cliente lo pone `transporte::cliente()`, OpenSSH del sistema).
- Mutagen en el portátil y su agente en la máquina del taller; `gh` autenticado para
  `self-install`.
- CLI `colab` con sesión y keyring para el pool; `cm-heavy`/`cm-sweep` instalados en la máquina
  del taller.
- En la máquina del taller: `tar`, `gzip`, `sha256sum`, `flock`, `tmux`, PostgreSQL del taller.
- En la VM de Colab: Node 22 (lo instala el bootstrap), `lld`/`clang` y `cargo-xwin`.

## 2. Instalación

```bash
sentinela self-install                 # binario Linux en el taller y .exe en el portátil, con sha256
sentinela config migrar --aplicar      # genera ~/.config/sentinela/config.toml desde el taller
sentinela config doctor                # valida config y entorno
sentinela guardia instalar-opencode    # plugin de la guardia en OpenCode V2
sentinela hook install --global        # hooks Git globales acotados al área (secretos + sello)
```

`self-install` exige árbol limpio y commit de código, y falla rápido si `cm-heavy` está
ocupado: primero commitea y pushea, luego instala. El `.exe` del portátil llega del mismo run
verde de `build-exe.yml` (sha256 verificado, respaldo `.prev`).

## 3. Inicio rápido

```bash
sentinela doctor                       # foto del entorno: host, RAM, disco, taller
sentinela ruta                         # por dónde saldrá la próxima compilación
sentinela check --all                  # gate de calidad de todos los proyectos activos
sentinela cargo check                  # type-check enrutado por la cascada
sentinela up <id> --sin-bd             # levanta un proyecto ya preparado, sin tocar la BD
```

## 4. Cómo funciona

```mermaid
flowchart LR
    A[Portátil: edición] --> B[Alcance por git diff + huella BLAKE3]
    B --> C{¿Qué toca?}
    C -->|lectura pura| D[taller sin cm-heavy]
    C -->|check/test| E[cm-heavy en el taller]
    C -->|frío o release| F[Pool: Colab → Freestyle → Instabox]
    F -->|binario validado| E
    E --> G[Sello verde]
    G --> H[sentinela close]
```

- **`sentinela cargo` enruta solo** (nunca eliges máquina): `R:` en RAM local (con guarda de
  RAM libre) → taller caliente → pool Colab (hasta 6 sesiones CPU; Google puede rechazar más de
  2 simultáneas con 412 según la cuenta) → Freestyle → Instabox → cola del taller con `exit 76`.
- **Target compartido en Colab:** `sentinela cargo` y `sentinela run --colab` usan
  `CARGO_TARGET_DIR=/content/target/<proyecto>` (con `release-rapido` y `release` en el `PATH`),
  así que dentro de la misma sesión el binario compilado por uno lo reutiliza el otro; recrear la
  sesión pierde `/content/target`. `sentinela cargo` avisa si `--release` pide `lto = "fat"`
  existiendo `[profile.release-rapido]`.
- **`run --colab` cae a cajas:** sin hueco Colab (sesiones ocupadas o sin sesión viva) corre en
  `freestyle-1`/`instabox-1` por prioridad antes de esperar `--espera-s`; reescribe las rutas
  `/content/target/<id>`, `/content/ws/<dir>`, `/content/cargo` y `/content/rustup` a las de la
  caja (`/content/node22/bin` se deja: la caja usa su node). `--colab-gpu` y `--solo-subir` no
  caen a cajas; el aviso `[sentinela -> <caja> (caja) | run --colab | 0 bytes SSD]` nombra la caja.
- **Empaque a cajas (V202):** el árbol y sus hermanas viajan en un `tar.gz` que arma
  `overflow::empaquetar` (vive en `overflow/hermanas.rs`). En Windows se usa el GNU tar de Git
  (`--force-local`) porque el bsdtar del sistema aborta el directorio ante una unión o enlace
  colgante (`Cannot stat: No such file or directory`), deja el tar incompleto y su `--exclude`
  no lo salta; si aun así `tar` no puede leer una ruta, se excluye y se reintenta con el aviso
  `sentinela: tar omite <ruta>`. El `infra` de un trabajador del pool queda en `motores.log`
  con su causa (`infra:<causa>`).
- **Poda de disco en cajas (V206):** `preflight` (script en `overflow/cajas/disco.rs`) poda lo
  de más de 7 días de `workspace_dir` y `target_dir` y, si falta disco para `min_libre_gb + 2`,
  borra lo más antiguo de `workspace_dir`, `target_dir`, `registry/src` y `git/checkouts`
  (topes 8/12/6/6) antes de medir.
- **`run --colab --traer REMOTO:LOCAL`:** baja archivos de la VM en la misma celda que el comando
  (repetible; la ruta remota es absoluta de la VM). La celda los emite en trozos base64 de 1 MiB
  solo si el comando terminó en 0 y sentinela los escribe al destino local verificando tamaño y
  sha256; con `--traer` no se cae a cajas y un fallo de bajada devuelve error (SG-221).
- **`cm-heavy`** serializa el trabajo pesado en la máquina del taller (un solo build a la vez,
  `taller.slice`): al encolar muestra titular y ventana; `exit 75` es bloqueo deliberado, no un
  fallo.
- **`cm-sweep`** poda cachés según presupuesto (objetivo 80 GB libres, suelo 60 GB; los targets
  `<proy>_main` activos no caducan por edad).
- **Mutagen** replica `~/taller/<id>` en la máquina del taller; la réplica no se edita ni se
  commitea.
- **`sentinela up` inteligente**: con huella al día salta `precompilar` y front sin `stop`
  previo; `--sin-compilar` usa el binario publicado y `--forzar-build` recompila siempre.
- **`permanente` en `dev` y en `build`**: en los dos modos las sesiones van en bucle de
  reinicio y registradas en `supervisar/` (las recrea `vigilar` y `stop --ociosos` no las toca);
  en `dev` son backend y Vite, con los dos túneles del proyecto. `modo` es el modo por defecto:
  `modo = "dev"` puede conservar el bloque `[build]` para `--build`.
- **La guardia** (`sentinela guardia`) intercepta en el portátil `ssh` directo, pesados locales
  (`cargo`, `npm run`…), `git` destructivo y legacy; el escape humano es `SENTINELA_PASAR=1`.

## 5. Referencia de comandos

| Intención | Comando | Notas |
|---|---|---|
| Gate | `sentinela check [--all] [--alcance]` | sello con 0 hallazgos; `--all` audita todo en 1 SSH |
| Probar | `sentinela test [filtro]` / `sentinela cargo test [filtro]` | filtrado al iterar; suite completa solo en cambios transversales |
| Cerrar | `sentinela close <id> --tarea <ID>` | exige sello vigente de la misma huella |
| Compilar | `sentinela cargo <args>` | enruta solo; `--release` y fríos van al pool; avisa si `--release` pide `lto = "fat"` y existe `[profile.release-rapido]` |
| Levantar | `sentinela up <id> [--sin-bd] [--sin-compilar] [--forzar-build]` | modo `build` por defecto en el taller |
| Calentar | `sentinela precalentar [proyecto\|--todos] [--instalar-cron]` | deja `_bin`, target y `dist` al día sin arrancar servicios |
| Parar | `sentinela stop <id>` / `sentinela stop --ociosos` | `--ociosos` baja `--dev` no permanentes sin actividad >6 h |
| Estado | `sentinela status [id]` / `sentinela doctor` / `sentinela cola` | RAM por proyecto, disco, titular de la cola |
| Ejecutar | `sentinela run [--colab] [--colab-gpu] [--out <archivo>] [--espera-s N] [--traer REMOTO:LOCAL] -- <cmd>` | lecturas puras sin `cm-heavy`; con `--out` la salida completa va al archivo y stdout solo lleva el resumen; pesados CPU a Colab y GPU a `taller-gpu` (T4); `--colab --solo-subir` sube el proyecto y sus hermanas sin ejecutar comando; `--colab --traer` baja archivos de la VM al destino local (trozos de 1 MiB verificados por tamaño y sha256, misma celda); `--espera-s` ajusta la espera de pool (300 s por defecto) y muestra quién ocupa cada sesión; en `--colab` comparte `CARGO_TARGET_DIR=/content/target/<proyecto>` con `sentinela cargo` (reutiliza el binario en la misma sesión) y un `.sh` con `cargo` directo no se bloquea pero avisa de que no hereda `--profile release-rapido` |
| Leer | `sentinela leer <archivo> [--tail N] [--resumen] [--max-linea N] [--completo]` | últimas líneas sin volcar archivos grandes al contexto; trunca líneas gigantes a 4096 B por defecto; `--completo` carga la línea entera solo si se pide |
| App de escritorio | `sentinela app <id>` | `.exe` xwin; si el taller está ocupado, desborda a Colab |
| Pool | `sentinela colab up\|status\|stop\|limpiar`, `sentinela ruta`, `sentinela uso --motores` | sesiones y telemetría del pool |
| Config | `sentinela config doctor\|migrar`, `sentinela docs-sync` | valida config; sincroniza `AGENTS*.md` y skills al taller con sha256 |
| Guardia | `sentinela guardia on\|off\|estado\|comprobar -- <cmd>` | bloqueo de vías paralelas en el portátil |

Códigos de salida: `0` ok · `1` hallazgos/fallo · `2` uso o config inválida · `75` cola o
recursos (bloqueo deliberado: reencola tal cual, no busques vía paralela) · `76` desborde (el
propio enrutado salta al siguiente motor).

## 6. Configuración

`~/.config/sentinela/config.toml` (permisos `0600`, nunca en el repo). El ejemplo versionado
está en `config/config.global.ejemplo.toml`; `sentinela config migrar` lo genera desde el
taller y `config doctor` valida las claves. Secciones principales:

- `[analisis]` — dónde corre el análisis (`taller` o `local`).
- `[taller]` — host, modo (`dedicado`/`cohospedado`), rutas remotas y credencial de la cola.
- `[disco]` — techo/suelo de caché en el taller y mínimos de arranque.
- `[guardia]` — modo del guard (`aviso`/`bloqueo`) y si está activo.
- `[sync]` — binario de Mutagen y exclusiones por proyecto (`.sentinelaignore`).
- `[bd]` — conexión PostgreSQL del taller (solo la principal; por proyecto, su `.env`).
- `[overflow]` y `[[overflow.trabajadores]]` — pool efímero: sesiones, timeouts, descubrimiento;
  `tipo = "colab-gpu"` con `gpu = "T4"` crea `taller-gpu` (auto-apagado 20 min) y solo se usa
  con `run --colab-gpu`.
- `[local_ram]` — `R:` local: activo, guardas de RAM libre y disco mínimo.
- `[registro]` y `[proyectos.<id>]` — proyectos activos/ignorados/legacy, puertos,
  `permanente`.
- `[dev_publico]` — Cloudflare Tunnel + Access para ver la UI sin túnel SSH.

## 7. Variables de entorno

- `SENTINELA_CONFIG` — ruta alternativa de `config.toml`.
- `SENTINELA_AREA` — raíz del área de trabajo cuando no se infiere.
- `SENTINELA_PASAR=1` — escape humano de la guardia (auditado en `guardia-bloqueos.log`).
- `SENTINELA_USO_LOG` — ruta del log de uso/motores.
- `SENTINELA_BIN` — binario a invocar en reinstalaciones.
- `CM_HEAVY_*` — mínimos de RAM/disco, espera y techo de memoria de la cola (`CM_HEAVY_MIN_MB`,
  `CM_HEAVY_TIMEOUT_S`, `CM_HEAVY_MIN_DISK_GB`, `CM_HEAVY_ESPERA`…).
- `MUTAGEN` — binario de Mutagen si no está en el `PATH`.
- `SENTINELA_ESTADO` — directorio de estado local.

## 8. Reglas y fixtures

- `sentinela reglas` lista las reglas; `sentinela explicar <regla>` explica una con ejemplos.
- Una regla = un archivo en `crates/sentinela-core/src/reglas/` (el archivo de la regla, sin
  contar el módulo de pruebas, se mantiene por debajo de ~150 líneas; si no cabe, se parte la
  regla) más fixtures `bueno.<ext>` (sin hallazgo) y `malo.<ext>` (con hallazgo) en
  `crates/sentinela-core/tests/fixtures/<regla>/`.
- Excepciones por proyecto: `[[excepcion]]` en `sentinela.toml` del repo, con motivo escrito.
- `.sentinelaignore` (sintaxis `.gitignore`) excluye carpetas ajenas o legacy; una subcarpeta
  con `.sentinelaignore` vacío queda ignorada entera (en la raíz vacío no ignora el proyecto).
- **Bases de interfaz compartidas:** `css-clase-huerfana` no marca como huérfana una clase que
  usan los proyectos *hermanos* que apuntan a la base en su propia configuración
  (`tsconfig.json`, `vite.config.*`, `package.json` con `"file:…"`). Nadie declara nada a mano:
  se leen esos manifiestos en el padre directo de la raíz y solo se suman los usos de clase.
- **Primitivas UI por autodescubrimiento:** `ui-primitiva-cruda` y `ui-primitiva-duplicada`
  exigen siempre las 8 primitivas estándar (`boton`, `dialogo`, `selector`, `entrada`,
  `area-texto`, `casilla`, `tabla`, `menu`) fuera de su componente centralizado; sin bypass
  inline (`sentinela-ok(...)` no calla estas reglas). `selector` cubre `<select>` en JSX y
  `createEl('select')`/`createElement('select')` en TS.
- **Inputs numéricos nativos:** `ui-input-numerico-crudo` marca `<input type="number">` y
  `<input type="range">` en TS/JS/HTML fuera de las primitivas (`primitivas/`, `primitives/`,
  `components/ui/`, `componentes/ui/`, `sistema-os/`); la receta cita `primitivas/campo-numero.ts`
  o `primitivas/slider.ts`.
- **Archivos truncados:** `archivo-truncado` marca JSON que termina antes de tiempo y llaves,
  cadenas o comentarios abiertos en Rust, TS/JS, Python y Go; excluye `.tsx`, `.jsx`, `.css`,
  `.yaml`, `.yml`, `.toml` y archivos de más de 256 KiB.

## 9. Consumo externo de `sentinela-core`

`sentinela-core` es un crate público (`MIT OR Apache-2.0`) sin dependencias del taller. Si lo
integras desde otro repo, **vendoriza o copia** `crates/sentinela-core` dentro del consumidor
(por ejemplo `vendor/sentinela-core`) en vez de usar una ruta relativa a un repo hermano: el
taller solo sincroniza el repo del consumidor y una ruta `../../sentinela/...` no existe en
Colab. La copia debe conservar un `Cargo.toml` autónomo (sin `workspace = true`); el manifiesto
de este repo ya lo es y una prueba de regresión lo exige. Detalle y verificación en
[`docs/consumo-sentinela-core.md`](consumo-sentinela-core.md).

## 10. Logs y telemetría

- `~/.local/share/sentinela/motores.log` — duración y motor de cada etapa pesada (la verdad de
  los tiempos está aquí, no en la shell del agente).
- `uso.log` — uso de comandos; `esperas.log` — esperas en `cm-heavy` (titular, ventana,
  expiraciones).
- `overflow.log` / `overflow-estado.tsv` / `creditos.tsv` — desbordes al pool, estado y
  créditos.
- `guardia-bloqueos.log` — cada bloqueo de la guardia (fecha y motivo, sin el comando).
- `taller-vigilante.log` — pasadas del vigilante y sesiones `--dev` ociosas apagadas.
- Lectura: `sentinela uso --motores`, `sentinela cola`, `sentinela ruta`, `sentinela doctor`.

## 11. Solución de problemas

- **`exit 75`**: cola o falta de recursos en el taller. Lanza en segundo plano, sigue con
  trabajo no pesado y reencola el mismo comando tal cual; mira el titular con `sentinela cola`.
- **`exit 76`**: desborde interno; el enrutado ya saltó al siguiente motor, nada que reencolar.
- **Túnel colgado en Windows**: si la shell no regresa tras un `up` terminado, el `ssh.exe` del
  túnel está reteniendo el pipe; el código lo corrige desheredando los handles std al lanzar el
  túnel.
- **`cm-heavy` ocupado**: `sentinela cola` nombra al titular; un titular vivo se espera.
- **Titular huérfano de `sentinela run`**: si el cliente o el ssh se corta, el `heavy` remoto sigue
  reteniendo `cm-heavy` y su scope compilando; `sentinela cola` muestra el PID y
  `sentinela cola --liberar <PID>` lo libera (solo con el PID del titular, con el candado tomado y
  si el proceso es de la cola). Un servidor lanzado con `sentinela run` retiene la cola mientras
  vive: acótalo con `timeout` (`sentinela run -- timeout 1800 npm run dev`) o sácalo del taller
  con `sentinela up`.
- **Colab sin cupo o sin sesión**: `sentinela colab status`; el pool cae a
  Freestyle/Instabox/taller.
- **`R:` sin RAM**: la guarda de `[local_ram]` no monta por debajo del mínimo libre (def. 5 GB).
- **`self-install` con árbol sucio**: commitea el código primero; el instalador se niega a
  ciegas.
- **`docs-sync` con sha distinto**: repite la orden; si persiste, el `AGENTS*.md` local cambió a
  mitad de copia.

## 12. Seguridad

- Lista blanca de host: solo el host declarado en `[taller]`; SSH con `BatchMode=yes`.
- `config.toml` con `0600`; secretos solo por `envRemoto` (nunca en Mutagen, logs ni commits).
- Las claves del pool viven en `overflow-*.env` locales, fuera del repo y de la config.
- `SENTINELA_PASAR=1` queda registrado en `guardia-bloqueos.log`.
- La VM de Colab no es confiable: se excluyen secretos del árbol que sube y el binario
  descargado se valida (ELF + glibc) antes de publicarlo.

## 13. Contribuir

- Ver [`CONTRIBUTING-AGENTES.md`](../CONTRIBUTING-AGENTES.md): edita en el portátil, compila solo
  con `sentinela cargo`, una regla por archivo con fixtures `bueno.*`/`malo.*`,
  `sentinela check --all` en 0 antes de cada commit, commits pequeños por bloque en `main`
  (nada de `git add .`).
- Nunca `cargo` directo: **compilar** es `sentinela cargo check|clippy|test`;
  `scripts/build-release.mjs` compila Linux + `sentinela.exe` (`cargo xwin`) y
  `scripts/run-cargo.mjs` es solo un shim que delega en `sentinela cargo`. Flags del taller:
  `--proyecto=<id>`, `--env=NOMBRE=valor` y `--prepath=<dir>` (repetibles);
  `--local`/`--remoto`/`--dry-run` no aplican y se avisan y descartan.

## 14. Licencia

`MIT OR Apache-2.0` (declarada en `Cargo.toml`).

## 15. Documentación relacionada

- [Integración con harnesses externos](integracion-harnesses-externos.md)
- [Consumo externo de `sentinela-core`](consumo-sentinela-core.md)
- [README del repositorio](../README.md)
