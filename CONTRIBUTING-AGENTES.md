# Cómo trabaja un agente en `sentinela`

1. `hostname; whoami` antes de nada: se edita en el portátil, se compila con la cascada de `sentinela cargo` (`R:` local → 66 → Colab Pro → Freestyle → Instabox → 66).
2. Nada de `cargo` a mano: `sentinela cargo <args>`. El target, la sesión de Mutagen, `R:` local y `cm-heavy` los pone el enrutado.
3. Una regla = un archivo `crates/sentinela-core/src/reglas/<regla>.rs` de menos de ~150 líneas sin contar el módulo de pruebas (si el archivo de la regla se pasa, se parte la regla), más
   `crates/sentinela-core/tests/fixtures/<regla>/bueno.<ext>` y `malo.<ext>` (sin hallazgo / con hallazgo). Si no cabe, se parte la regla.
4. Desde `S1a`: `sentinela check --all` sobre este repo tiene que dar 0 hallazgos antes de cada
   commit. Sin eso, la etapa no cierra.
5. Commits pequeños, un bloque por commit, en `main`. Nada de `git add .`.
6. `unwrap`, `expect`, `panic!`, `todo!()` y `dbg!` están denegados por el workspace: en producción
   se devuelve error, en tests se usa `assert!` o se anota `#[allow]` local con motivo.
