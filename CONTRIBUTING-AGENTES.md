# Cómo trabaja un agente en `sentinela`

1. `hostname; whoami` antes de nada: se edita en el portátil, se compila en la VPS principal.
2. Nada de `cargo` a mano: `node scripts/run-cargo.mjs <args>`. El target, la sesión de Mutagen y
   el `cm-heavy` los pone `rcargo.mjs`.
3. Una regla = un archivo `crates/sentinela-core/src/reglas/<regla>.rs` de menos de 150 líneas, más
   `tests/fixtures/<regla>/positivo.<ext>` y `negativo.<ext>`. Si no cabe, se parte la regla.
4. Desde `S1a`: `sentinela check --all` sobre este repo tiene que dar 0 hallazgos antes de cada
   commit. Sin eso, la etapa no cierra.
5. Commits pequeños, un bloque por commit, en `main`. Nada de `git add .`.
6. `unwrap`, `expect`, `panic!`, `todo!()` y `dbg!` están denegados por el workspace: en producción
   se devuelve error, en tests se usa `assert!` o se anota `#[allow]` local con motivo.
