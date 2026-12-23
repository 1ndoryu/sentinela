# sentinela

Gate y mando del taller en un solo binario Rust: análisis léxico de reglas, clasificación de
alcance por `git diff`, cola `heavy` y limpieza `sweep-dev` de la VPS principal, y el mando operativo
(`up`, `stop`, `status`, `app`, `close`…).

**Estado: beta (`0.1.0`), gate oficial desde el 2026-12-14 por decisión de la usuaria.**
Sentinel y VarSense son **legacy: no se usan**. `sentinela` puede tener errores y falsos
positivos; cuando aparecen se corrigen en este repo (regla o código, con prueba) y se reinstala
con `self-install`. No hay convivencia de 48–72 h ni puerta `v1.0.0` pendiente: el «corte» ya
está hecho en protocolo (`AGENTS.md` §7) y el lote `root` de aislamiento de la 66 (`M1`) ya está
aplicado desde el 2026-12-14; queda la migración de los wrappers por proyecto (`S7.7`).

## Crates

| Crate | Papel |
|---|---|
| `sentinela-core` | Motor léxico, reglas (1 regla = 1 archivo < 150 líneas + fixtures) |
| `sentinela-alcance` | Clasificador de alcance por `git diff` y caché BLAKE3 |
| `sentinela-infra` | `heavy`, `sweep-dev`, `sonda`, `vigilar` en la VPS principal |
| `sentinela-taller` | Transporte al taller, arranques, artefactos, cierre |
| `sentinela-cli` | Binario `sentinela` |

## Compilar

Nunca `cargo` directo: `sentinela cargo` enruta solo (`R:` local → 66 → Colab Pro (pool en paralelo; config máx. 2 por límite de la cuenta, código hasta 6, SG-47; sin caché de dependencias (Fase 0: fetch ~2 s ≪ subida ~120 s, SG-52)) → Freestyle →
Instabox → 66). `sentinela self-install` instala el binario Linux de la 66 y, en el portátil, el
`.exe` de Windows del mismo run de `build-exe.yml` (sha256 verificado y `.prev`); el `.exe` de
cambios sin run verde se compila con `sentinela cargo xwin` o el workflow (Sengi Basic 8).

```
sentinela cargo check
sentinela cargo clippy --all-targets -- -D warnings
sentinela cargo test
node scripts/build-release.mjs          # Linux + sentinela.exe (cargo xwin)
```

`run-cargo.mjs` es solo un shim que delega en `sentinela cargo`. Flags del taller, antes del
subcomando o dentro de los argumentos: `--proyecto=<id>`, `--env=NOMBRE=valor` (repetible) y
`--prepath=<dir>` (repetible, antepone al `PATH` del taller). `--local`, `--remoto` y `--dry-run`
no aplican —`sentinela cargo` siempre compila en el taller— y se avisan y descartan.

## Calidad, guard y bloqueos

- `sentinela check --todos [--json]` audita todos los proyectos activos en 1 solo SSH a la 66.
- **Bases de interfaz compartidas:** `css-clase-huerfana` no marca como huérfana una clase que usan
  los proyectos *hermanos* que apuntan a la base en su propia configuración (`tsconfig.json`,
  `vite.config.*`, `package.json` con `"file:…"`). Nadie declara nada a mano: se leen esos
  manifiestos en el padre directo de la raíz y solo se suman los usos de clase.
  Límite conocido: un consumidor fuera de las carpetas hermanas, o que importe el CSS por ruta
  relativa sin declararlo en ningún manifiesto, no se detecta (pide excepción escrita con motivo).
- **Primitivas UI por autodescubrimiento (SG-54):** `ui-primitiva-cruda` y `ui-primitiva-duplicada` exigen siempre las 8 primitivas estándar (`boton`, `dialogo`, `selector`, `entrada`, `area-texto`, `casilla`, `tabla`, `menu`) fuera de su componente centralizado. El dueño se infiere del árbol (y de la base hermana declarada en `tsconfig`/`vite.config`/`package.json`): si existe, el mensaje lo cita (`usa <Boton> (…/Boton.tsx) en vez de <button> crudo`); si no, pide crearlo en `ui/` o `componentes/`. No hay bypass inline (`sentinela-ok(...)` no calla estas reglas): la salida es `[[excepcion]]` en `sentinela.toml` o la sección opcional `[ui]` (`excluir = [...]`, `omitir_primitivas = [...]`) del mismo archivo. `sentinela reglas` lista también las reglas `DE_ARBOL` (familia `Arbol`).
- `.sentinelaignore` (sintaxis `.gitignore`) excluye carpetas ajenas o legacy; una subcarpeta con `.sentinelaignore` vacío queda ignorada entera (en la raíz vacío no ignora el proyecto).
- `sentinela guardia` (`on|off|estado|modo aviso|bloqueo|comprobar -- <cmd>|hook-claude|instalar-opencode`) bloquea `ssh`/`scp`/`sftp`, pesados locales, `git` destructivo y legacy; `coolify-manager` siempre pasa; escape `SENTINELA_PASAR=1`. Wrappers: `scripts/guardia.bash`, `scripts/guardia.ps1` (los perfiles de PowerShell 5.1 y 7 cargan `guardia.ps1`). En OpenCode V2 el plugin local `~/.config/opencode/plugins/sentinela-guardia.js` (`sentinela.guardia`, hooks `execute.before` y `shell.create.before` → `hook-claude`) bloquea `shell` directo, `tools.shell` dentro de `execute` y el shell directo de la API/UI (`POST /api/session/{id}/shell`), sin aceptar `SENTINELA_PASAR` inline; el plugin se versiona en `scripts/guardia-opencode.js` y se reinstala con `sentinela guardia instalar-opencode`.
- `sentinela run` (SG-26/SG-32): las lecturas puras (directas o `bash -c`/`-lc` con solo binarios de lectura, sin `>`, `tee`, `sed -i` ni `$(...)`) van sin `cm-heavy`, sin `mutagen flush` y sin registro; dentro de `sentinela run` salen con `75` `sleep`/`Start-Sleep`, `while ... sleep`, `nohup`/`setsid`/`disown`, `tmux new-session`/`new`, `base64 -d`, los scripts `bash`/`sh` (u `source`/`.`/`./script.sh`, con prefijos neutros o asignaciones) que invoquen `cargo`/`rustc` directo (redirige a `sentinela cargo …` o `sentinela run --colab`), y los scripts de trabajo CPU pesado no-cargo (`render`, `auditar`, `npm`, `vite`, `pytest`…) que deben ir con `sentinela run --colab -- …`.
- `sentinela ram status` muestra RAM y disco libre de `R:`; `sentinela ram limpiar` poda targets viejos de `R:` (de otros proyectos y con al menos 1 h de antigüedad) con el umbral `[local_ram] min_disco_gb` (1 GB por defecto) sin tocar el proyecto actual.
- `sentinela hook install --global` instala hooks de Git globales (`core.hooksPath`) acotados a `area-trabajo`: `pre-commit` (secretos + `privacidad --staged`) y `pre-push` (sello).

## Configuración

`~/.config/sentinela/config.toml` (0600) y su ejemplo en `config/config.global.ejemplo.toml`.
`config/` del repo no guarda nada privado.
