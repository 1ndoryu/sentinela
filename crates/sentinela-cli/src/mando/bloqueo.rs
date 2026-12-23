//! Serializa los comandos que mueven un proyecto: dos agentes en el mismo repo se esperan
//! (SG-73 REV-36: fuera de `main.rs`).

/// Serializa los comandos que mueven un proyecto: dos agentes en el mismo repo se esperan.
pub fn con_bloqueo(id: &str, dentro: impl FnOnce() -> i32) -> i32 {
    match sentinela_taller::bloqueo::tomar_o_bloquear(id) {
        Ok(bloqueo) => {
            let codigo = dentro();
            bloqueo.soltar();
            codigo
        }
        Err(codigo) => codigo,
    }
}
