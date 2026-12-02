//! Contrato mínimo del binario: `--version` y `--help` responden sin config.
//!
//! [por que devuelven Result] El workspace deniega `unwrap`/`expect`/`panic!` también aquí, y
//! una prueba no necesita una excepción: con `?` un binario que no arranca falla con su error.

use std::error::Error;
use std::process::Command;

fn bin() -> Result<Command, Box<dyn Error>> {
    // [por que `option_env!`] `env!` no compila bajo `clippy --all-targets` (cargo solo define
    // CARGO_BIN_EXE_* al compilar la prueba con `cargo test`) y `expect` está denegado.
    let ruta = option_env!("CARGO_BIN_EXE_sentinela")
        .ok_or("CARGO_BIN_EXE_sentinela: lanza la prueba con `cargo test`, no con clippy")?;
    Ok(Command::new(ruta))
}

#[test]
fn version_imprime_la_del_paquete() -> Result<(), Box<dyn Error>> {
    let salida = bin()?.arg("--version").output()?;
    assert!(salida.status.success());
    let texto = String::from_utf8_lossy(&salida.stdout);
    assert!(texto.contains(env!("CARGO_PKG_VERSION")), "salida: {texto}");
    Ok(())
}

#[test]
fn help_lista_config() -> Result<(), Box<dyn Error>> {
    let salida = bin()?.arg("--help").output()?;
    assert!(salida.status.success());
    assert!(String::from_utf8_lossy(&salida.stdout).contains("config"));
    Ok(())
}
