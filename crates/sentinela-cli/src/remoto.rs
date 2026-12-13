/*! Puente portátil → 89: el manifiesto viaja por la entrada estándar de la misma conexión.

[por que stdin y no `scp`] Un `scp` es una segunda vía a la misma máquina y deja un archivo suelto
si el comando falla. Con stdin, el manifiesto y la orden son un solo paso: o llegan los dos, o no
llega ninguno.

[por que `BatchMode=yes`] Un gate no puede quedarse esperando una contraseña: si falta la clave,
`ssh` falla y se dice. */

use std::io::Write as _;

/// Ejecuta `orden` en `host` con `entrada` en su stdin. Devuelve el código de salida del remoto.
pub fn delegar(host: &str, orden: &str, entrada: &[u8]) -> i32 {
    let mut hijo = match std::process::Command::new("ssh")
        .args(["-o", "BatchMode=yes", "-o", "ConnectTimeout=10", "-o", "ServerAliveInterval=30", host, orden])
        .stdin(std::process::Stdio::piped())
        .spawn()
    {
        Ok(h) => h,
        Err(e) => {
            eprintln!("sentinela: no se pudo abrir ssh: {e}");
            return 2;
        }
    };
    if let Some(mut destino) = hijo.stdin.take() {
        // Si el remoto cerró antes, `write_all` falla; el código de salida de ssh lo dirá mejor.
        let _ = destino.write_all(entrada);
    }
    match hijo.wait() {
        Ok(s) if s.success() => 0,
        // El código viaja intacto: `75` (taller ocupado) y `2` (error) no son «hay hallazgos».
        Ok(s) => s.code().unwrap_or(1).clamp(1, 254),
        Err(e) => {
            eprintln!("sentinela: ssh terminó mal: {e}");
            2
        }
    }
}

/// Deja el manifiesto en la 89 y ejecuta allí el mismo binario. `orden` ya lleva la ruta de destino.
pub fn delegar_manifiesto(host: &str, orden: &str, manifiesto: &sentinela_alcance::Manifiesto) -> i32 {
    match serde_json::to_string_pretty(manifiesto) {
        Ok(texto) => delegar(host, orden, texto.as_bytes()),
        Err(e) => {
            eprintln!("sentinela: no se pudo serializar el alcance: {e}");
            2
        }
    }
}

/// `self-install`: compila en la 89 desde la réplica y cambia el binario dejando `.prev`.
///
/// [por que no se copia el binario del portátil] El portátil es Windows: su `.exe` no corre en
/// Linux. La fuente ya está en la réplica, así que se compila allí, dentro de `cm-heavy`.
pub fn self_install(host: &str, dir: &str) -> i32 {
    // `bash -lc` no es adorno: por ssh no interactivo el PATH no trae `~/.cargo/bin`, y `cm-heavy`
    // no encuentra `cargo`. La sesión de login sí carga el PATH del taller.
    let compilar = sentinela_taller::cita::cita(
        "cargo build --release --target-dir /var/tmp/glory-target/sentinela_self",
    );
    let orden = format!(
        "set -e; cd {} && cm-heavy bash -lc {} && \
         install -m 755 /var/tmp/glory-target/sentinela_self/release/sentinela ~/.local/bin/sentinela.new && \
         [ ! -e ~/.local/bin/sentinela ] || cp -a ~/.local/bin/sentinela ~/.local/bin/sentinela.prev; \
         mv ~/.local/bin/sentinela.new ~/.local/bin/sentinela && \
         ~/.local/bin/sentinela explicar archivo-enorme | head -1 && \
         ~/.local/bin/sentinela --version",
        sentinela_taller::cita::cita(dir),
        compilar,
    );
    let codigo = delegar(host, &orden, b"");
    if codigo != 0 { eprintln!("sentinela: la instalación en {host} falló (código {codigo})"); }
    codigo
}

/// Ruta del manifiesto en la 89, una por proyecto.
pub fn ruta_remota(proyecto: &str) -> String {
    format!(
        "~/.local/share/sentinela/alcance/{}.json",
        sentinela_alcance::cache::sanear(proyecto),
    )
}
