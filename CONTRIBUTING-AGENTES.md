# Cómo trabaja un agente en `sentinela`

Este repositorio se construye y usa en dos perfiles:

- **Perfil público** (`cargo build --release -p sentinela-cli --no-default-features`): sin configuración ni taller; conserva `check`, `reglas`, `explicar`, `problemas`, `alcance`, `guardia`, `hook`, `leer`, `privacidad` y `plugin`. Cualquier cambio en `sentinela-core`, `sentinela-alcance`, la guardia portátil o la CLI base debe funcionar sin `config.toml` y sin hosts ni rutas de un taller concreto.
- **Perfil taller** (feature `taller`, activa por defecto): añade los comandos de mando (`cargo`, `test`, `run`, `up`, `stop`, `colab`, `ram`, `self-install`, `docs-sync`, `doctor`, `ruta`, `cola`). Los cambios de operación del taller van en `sentinela-base` (`config.rs`, `taller.rs`), `sentinela-taller`, `sentinela-infra` y `sentinela-cli`.

1. `hostname; whoami` antes de nada: se edita en el portátil, se compila con la cascada de `sentinela cargo` (`R:` local → taller → Colab Pro → Freestyle → Instabox → taller).
2. Nada de `cargo` a mano: `sentinela cargo <args>`. El target, la sesión de Mutagen, `R:` local y `cm-heavy` los pone el enrutado.
3. Una regla = un archivo `crates/sentinela-core/src/reglas/<regla>.rs` de menos de ~150 líneas sin contar el módulo de pruebas (si el archivo de la regla se pasa, se parte la regla), más
   `crates/sentinela-core/tests/fixtures/<regla>/bueno.<ext>` y `malo.<ext>` (sin hallazgo / con hallazgo).
4. `sentinela check --all` sobre este repo tiene que dar 0 hallazgos antes de cada commit. Sin eso, la etapa no cierra.
5. Commits pequeños, un bloque por commit, en `main`. Nada de `git add .`.
6. `unwrap`, `expect`, `panic!`, `todo!()` y `dbg!` están denegados por el workspace: en producción
   se devuelve error, en tests se usa `assert!` o se anota `#[allow]` local con motivo.
7. Las guías públicas viven en `docs/`; el registro interno de desarrollo (`Agente/`) no forma parte de la documentación pública.
