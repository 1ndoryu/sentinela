/*! Puente portátil → taller: el manifiesto viaja por la entrada estándar de la misma conexión.

[por que stdin y no `scp`] Un `scp` es una segunda vía a la misma máquina y deja un archivo suelto
si el comando falla. Con stdin, el manifiesto y la orden son un solo paso: o llegan los dos, o no
llega ninguno.

[por que `BatchMode=yes`] Un gate no puede quedarse esperando una contraseña: si falta la clave,
`ssh` falla y se dice. */

use std::io::Write as _;

/// Binario de `sentinela` en el taller, con ruta absoluta bajo `$HOME`.
///
/// [por que no va el nombre a secas] El ssh no interactivo no trae `~/.local/bin` en el PATH: un
/// `sentinela` pelado salía con 127 («command not found») aunque el taller lo tuviera instalado.
/// `"$HOME"` entre comillas dobles lo expande el shell remoto y aguanta rutas con espacios.
pub const SENTINELA_REMOTO: &str = "\"$HOME/.local/bin/sentinela\"";

/// Orden remota común: deja el manifiesto por stdin y ejecuta `sentinela <sub>` en el taller.
pub fn orden_con_manifiesto(destino: &str, sub: &str) -> String {
    format!(
        "mkdir -p ~/.local/share/sentinela/alcance && cat > {destino} && {SENTINELA_REMOTO} {sub}"
    )
}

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
        Ok(s) => codigo_de_salida(s.code()),
        Err(e) => {
            eprintln!("sentinela: ssh terminó mal: {e}");
            2
        }
    }
}

/// Código del remoto tal cual; `1` si el proceso murió sin código propio.
fn codigo_de_salida(codigo: Option<i32>) -> i32 {
    codigo.unwrap_or(1).clamp(1, 254)
}


/// Deja el manifiesto en el taller y ejecuta allí el mismo binario. `orden` ya lleva la ruta de destino.
pub fn delegar_manifiesto(host: &str, orden: &str, manifiesto: &sentinela_alcance::Manifiesto) -> i32 {
    match serde_json::to_string_pretty(manifiesto) {
        Ok(texto) => delegar(host, orden, texto.as_bytes()),
        Err(e) => {
            eprintln!("sentinela: no se pudo serializar el alcance: {e}");
            2
        }
    }
}

/// `self-install`: compila en el taller desde la réplica y cambia el binario dejando `.prev`.
///
/// [por que no se copia el binario del portátil] El portátil es Windows: su `.exe` no corre en
/// Linux. La fuente ya está en la réplica, así que se compila allí, dentro de `cm-heavy`.
/// Orden remota que instala el binario recibido por stdin, verificando su sha256 antes de
/// pisar nada y dejando `.prev` (SG-25: el binario viene de GitHub Actions, no de la 66).
fn orden_instalar_artefacto(sha_hex: &str) -> String {
    format!("set -e; cat > $HOME/.local/bin/sentinela.new; chmod 755 $HOME/.local/bin/sentinela.new; echo \"{sha_hex}  $HOME/.local/bin/sentinela.new\" | sha256sum -c - >/dev/null; $HOME/.local/bin/sentinela.new --version >/dev/null; $HOME/.local/bin/sentinela.new explicar archivo-enorme >/dev/null; ( if test -f $HOME/.local/bin/sentinela; then cp -a $HOME/.local/bin/sentinela $HOME/.local/bin/sentinela.prev; fi ); mv $HOME/.local/bin/sentinela.new $HOME/.local/bin/sentinela; $HOME/.local/bin/sentinela --version")
}

/// Binario Linux del último `build-exe.yml` en verde en `main`, vía `gh` (SG-25).
/// `None` si `gh` no está, no hay run en verde o la descarga falla: se compila en el taller.
fn artefacto_linux_reciente() -> Option<(Vec<u8>, String, String)> {
    let salida = std::process::Command::new("gh")
        .args(["run", "list", "-R", "1ndoryu/sentinela", "--workflow", "build-exe.yml", "--branch", "main", "--status", "success", "--limit", "1", "--json", "databaseId"])
        .output().ok()?;
    if !salida.status.success() { return None; }
    let texto = String::from_utf8_lossy(&salida.stdout);
    let id: String = texto.chars().filter(|c| c.is_ascii_digit()).collect();
    if id.is_empty() { return None; }
    let base = std::env::temp_dir().canonicalize().unwrap_or_else(|_| std::env::temp_dir());
    let dir = base.join(format!("sentinela-self-{id}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).ok()?;
    let descarga = std::process::Command::new("gh")
        .args(["run", "download", &id, "-R", "1ndoryu/sentinela", "-n", "sentinela-linux", "-D", &dir.to_string_lossy()])
        .status().ok()?;
    if !descarga.success() { let _ = std::fs::remove_dir_all(&dir); return None; }
    let bytes = std::fs::read(dir.join("sentinela-linux")).ok()?;
    let sha_txt = std::fs::read_to_string(dir.join("sentinela-linux.sha256")).ok()?;
    let sha = sha_txt.split_whitespace().next()?.to_owned();
    let _ = std::fs::remove_dir_all(&dir);
    Some((bytes, sha, id))
}

/// Resumen de una línea y registro en `motores.log` (SG-25: nada de builds mudos de 3-5 min).
fn registrar_self_install(origen: &str, duracion_s: u64, bytes: u64, ok: bool) {
    println!("[sentinela -> {origen} | self-install | {duracion_s}s]");
    sentinela_taller::uso::registrar_motor(origen, "sentinela", "self-install", if ok { "ok" } else { "fallo" }, duracion_s, 0, bytes, 0.0);
}

pub fn self_install(host: &str, dir: &str, rollback: bool) -> i32 {
    if rollback {
        // Vuelta atrás: el `.prev` que dejó la última instalación vuelve a su sitio y se prueba.
        let orden = "set -e; BIN=$HOME/.local/bin/sentinela; \
             if ! test -f $BIN.prev; then echo 'sentinela: no hay .prev para volver atrás'; exit 1; fi; \
             mv $BIN $BIN.bad; mv $BIN.prev $BIN; \
             if $BIN --version >/dev/null; then echo \"rollback OK: $($BIN --version)\"; exit 0; fi; \
             mv $BIN.bad $BIN; echo 'sentinela: el .prev tampoco arranca; restaurado'; exit 1";
        let codigo = delegar(host, orden, b"");
        if codigo != 0 { eprintln!("sentinela: rollback en {host} falló (código {codigo})"); }
        return codigo;
    }
    // `bash -lc` no es adorno: por ssh no interactivo el PATH no trae `~/.cargo/bin`, y `cm-heavy`
    // no encuentra `cargo`. La sesión de login sí carga el PATH del taller.
    let inicio = std::time::Instant::now();
    if let Some((bytes, sha, run_id)) = artefacto_linux_reciente() {
        eprintln!("[sentinela -> github-actions-{run_id} | self-install] artefacto descargado, instalando...");
        let orden = orden_instalar_artefacto(&sha);
        let codigo = delegar(host, &orden, &bytes);
        registrar_self_install(&format!("github-actions-{run_id}"), inicio.elapsed().as_secs(), bytes.len() as u64, codigo == 0);
        if codigo == 0 { return 0; }
        eprintln!("sentinela: el artefacto de GitHub no instaló (código {codigo}); compilo en el taller");
    }
    eprintln!("[sentinela -> taller-66 | self-install] compilando con cm-heavy...");
    let compilar = sentinela_taller::cita::cita(
        "cargo build --release --target-dir /var/tmp/glory-target/sentinela_self",
    );
    // El binario nuevo se prueba ANTES de pisar el que corre; si no arranca, no se toca nada.
    // La cadena va toda con `&&` (un `;` después del `if` hacía el `mv` aunque el build fallara) y
    // el log del build se imprime si algo se rompe.
    let orden = format!(
        "set -e; cd {} && \
         if ! cm-heavy bash -lc {} >/tmp/sentinela-self.log 2>&1; then echo 'sentinela: falló el build'; tail -5 /tmp/sentinela-self.log; exit 1; fi && \
         install -m 755 /var/tmp/glory-target/sentinela_self/release/sentinela $HOME/.local/bin/sentinela.new && \
         $HOME/.local/bin/sentinela.new --version >/dev/null && \
         $HOME/.local/bin/sentinela.new explicar archivo-enorme >/dev/null && \
         ( if test -f $HOME/.local/bin/sentinela; then cp -a $HOME/.local/bin/sentinela $HOME/.local/bin/sentinela.prev; fi ) && \
         mv $HOME/.local/bin/sentinela.new $HOME/.local/bin/sentinela && \
         $HOME/.local/bin/sentinela --version",
        ruta_remota_citada(dir),
        compilar,
    );
    let codigo = delegar(host, &orden, b"");
    registrar_self_install("taller-66", inicio.elapsed().as_secs(), 0, codigo == 0);
    if codigo != 0 { eprintln!("sentinela: la instalación en {host} falló (código {codigo})"); }
    codigo
}

/// Cita una ruta del taller dejando que `$HOME` lo expanda el shell remoto.
///
/// [por que] `~/taller/x` entre comillas es un directorio llamado `~`: el shell no toca la tilde
/// dentro de comillas. `"$HOME"/'taller/x'` sí se expande y aguanta espacios en el id.
fn ruta_remota_citada(dir: &str) -> String {
    match dir.strip_prefix("~/") {
        Some(resto) => format!("\"$HOME\"/{}", sentinela_taller::cita::cita(resto)),
        None => sentinela_taller::cita::cita(dir),
    }
}

/// Ruta del manifiesto en el taller, una por proyecto.
pub fn ruta_remota(proyecto: &str) -> String {
    format!(
        "~/.local/share/sentinela/alcance/{}.json",
        sentinela_alcance::cache::sanear(proyecto),
    )
}

#[cfg(test)]
mod pruebas {
    use super::{codigo_de_salida, orden_con_manifiesto};

    /// `75` y `2` cruzan el ssh intactos: aplastarlos a `1` convertiría «taller ocupado» en
    /// «hay hallazgos», y el agente reintentaría contra un gate que nunca corrió.
    #[test]
    fn la_orden_de_artefacto_verifica_sha_y_deja_prev() {
        let orden = super::orden_instalar_artefacto("abc123");
        assert!(orden.contains("sha256sum -c"), "{orden}");
        assert!(orden.contains("abc123"), "{orden}");
        assert!(orden.contains("sentinela.prev"), "{orden}");
        assert!(orden.contains("cat > $HOME/.local/bin/sentinela.new"), "{orden}");
    }

    #[test]
    fn los_codigos_del_remoto_no_se_aplanan() {
        assert_eq!(codigo_de_salida(Some(75)), 75);
        assert_eq!(codigo_de_salida(Some(2)), 2);
        assert_eq!(codigo_de_salida(Some(1)), 1);
        assert_eq!(codigo_de_salida(None), 1);
    }

    /// La orden remota llama al binario con ruta absoluta bajo `$HOME`, no a uno del PATH.
    #[test]
    fn la_orden_remota_usa_el_binario_del_taller() {
        let orden = orden_con_manifiesto("~/.local/share/sentinela/alcance/x.json", "check --en-taller");
        assert!(orden.contains("\"$HOME/.local/bin/sentinela\" check --en-taller"), "{orden}");
        assert!(!orden.contains(" sentinela check"), "{orden}");
    }
}
