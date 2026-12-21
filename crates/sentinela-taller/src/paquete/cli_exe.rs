/*! `sentinela app <id>` para un binario CLI de Windows (`appCli` en la ficha).

[por que el mismo verbo que la app de escritorio] Para el agente es la misma pregunta («déjame el
`.exe` nuevo en el portátil»), y la diferencia está en cómo se prueba: una app Tauri no contesta
`--version` (abre una ventana), un CLI sí. Separarlos en dos comandos obligaría a recordar cuál es
cuál.

[por que se compila en el taller] El portátil no tiene toolchain MSVC; el taller sí tiene `cargo-xwin` y
`lld-link`. El `.exe` viaja de vuelta por el mismo `ssh` de `traer`, no por `scp`.

[por que se instala y luego se prueba] Copiar el archivo no es entregar: si el binario nuevo no
arranca, el que había queda inservible en el sitio del comando. Primero se instala en `.nuevo`, se
prueba con `--version` y solo entonces se renombra. */

use std::path::PathBuf;
use std::process::Command;

use crate::cita::cita;
use crate::contexto::Contexto;
use crate::ficha::AppCli;
use crate::{config, transporte};

use crate::ciclo::{Informe, validar};

/// Triple del build cruzado: sin `--target` `cargo xwin` compila para Linux en silencio.
const TARGET: &str = "x86_64-pc-windows-msvc";
const XWIN_CACHE: &str = "XWIN_CACHE_DIR=$HOME/.local/share/cargo-xwin";

/// `sentinela app <id>` cuando la ficha declara `appCli`.
pub fn ejecutar(ctx: &Contexto, id: &str) -> Informe {
    match intentar(ctx, id) {
        Ok(resumen) => Informe::ok(resumen),
        Err(e) => Informe::mal(format!("app {id}: {e}")),
    }
}

fn intentar(ctx: &Contexto, id: &str) -> anyhow::Result<String> {
    let ficha = ctx.ficha(id)?;
    let cli = ficha.app_cli.as_ref()
        .ok_or_else(|| anyhow::anyhow!("la ficha no declara appCli"))?;
    validar(ctx, ficha)?;
    let ajustes = config::ajustes()?;
    let replica = format!("{}/{}", ajustes.dir_remoto.trim_end_matches('/'), id);
    let destino = PathBuf::from(&cli.instalado);
    let target_dir = format!("{}/{id}", ajustes.target_base);

    let orden = orden_build(cli, &target_dir);
    let completo = format!(
        "cd {} && cm-heavy bash -lc {}",
        cita(&replica.replace("~/", "$HOME/")),
        cita(&orden),
    );
    let codigo = transporte::correr_heredando(&ajustes, &completo)?;
    if codigo != 0 {
        anyhow::bail!("el build del `.exe` salió con {codigo} (revisa la salida de arriba)");
    }

    let remoto = format!("{target_dir}/{TARGET}/release/{}.exe", cli.binario);
    let tamano = transporte::traer(&ajustes, &remoto, &destino)?;

    // Instalación atómica: `.nuevo` → probar → `.prev` → sitio final. En Windows no se puede
    // sobrescribir un `.exe` en ejecución, pero sí renombrarlo.
    let nuevo = con_sufijo(&destino, ".nuevo");
    std::fs::copy(&destino, &nuevo)?;
    let version = probar(&nuevo)?;
    let previo = con_sufijo(&destino, ".prev");
    if destino.is_file() { std::fs::rename(&destino, &previo)?; }
    std::fs::rename(&nuevo, &destino)?;
    std::fs::write(con_sufijo(&destino, ".version"), format!("{version}\n"))?;

    Ok(format!(
        "app {id}: {} de {tamano} bytes instalado en {} (`{version}`); versión en .version",
        cli.binario, destino.display()
    ))
}

/// `cargo xwin build --release` con el paquete, el binario, el target y el cache de xwin.
///
/// [por que `--prepath`] En el taller `lld-link` vive en `/usr/lib/llvm-18/bin`, que no está en el
/// `PATH` de una sesión no interactiva; sin él `cargo-xwin` falla al enlazar.
/// `sentinela app <id>` cuando la ficha declara `appGui` (SG-20): como el CLI, pero sin
/// probar con `--version` (abriria la ventana): la identidad es el tamano + el sha256.
pub fn ejecutar_gui(ctx: &Contexto, id: &str) -> Informe {
    match intentar_gui(ctx, id) {
        Ok(resumen) => Informe::ok(resumen),
        Err(e) => Informe::mal(format!("app {id}: {e}")),
    }
}

fn intentar_gui(ctx: &Contexto, id: &str) -> anyhow::Result<String> {
    let ficha = ctx.ficha(id)?;
    let gui = ficha.app_gui.as_ref()
        .ok_or_else(|| anyhow::anyhow!("la ficha no declara appGui"))?;
    validar(ctx, ficha)?;
    let ajustes = config::ajustes()?;
    let replica = format!("{}/{}", ajustes.dir_remoto.trim_end_matches('/'), id);
    let destino = PathBuf::from(&gui.instalado);
    let target_dir = format!("{}/{id}", ajustes.target_base);
    // Front previo si la ficha declara comandos.build (el plugin empotra su dist).
    if let Some(build) = ficha.comandos.get("build").map(|s| s.trim()).filter(|s| !s.is_empty()) {
        let completo = format!("cd {} && cm-heavy bash -lc {}", cita(&replica.replace("~/", "$HOME/")), cita(build));
        let codigo = transporte::correr_heredando(&ajustes, &completo)?;
        if codigo != 0 {
            anyhow::bail!("el front previo (comandos.build) salio con {codigo}");
        }
    }
    let como_cli = AppCli {
        binario: gui.binario.clone(),
        instalado: gui.instalado.clone(),
        paquete: Some(gui.paquete.clone()),
        prepath: gui.prepath.clone().or_else(|| Some("/usr/lib/llvm-18/bin".to_owned())),
        env: gui.env.clone(),
    };
    let orden = orden_build(&como_cli, &target_dir);
    let completo = format!(
        "cd {} && cm-heavy bash -lc {}",
        cita(&replica.replace("~/", "$HOME/")),
        cita(&orden),
    );
    let codigo = transporte::correr_heredando(&ajustes, &completo)?;
    if codigo != 0 {
        anyhow::bail!("el build del `.exe` GUI salio con {codigo} (revisa la salida de arriba)");
    }
    let remoto = format!("{target_dir}/{TARGET}/release/{}.exe", gui.binario);
    if let Some(padre) = destino.parent() { std::fs::create_dir_all(padre)?; }
    let nuevo = con_sufijo(&destino, ".nuevo");
    let tamano = transporte::traer(&ajustes, &remoto, &nuevo)?;
    if tamano == 0 {
        anyhow::bail!("el `.exe` traido pesa 0 bytes: no se instala");
    }
    let esperado = transporte::sha256_remoto(&ajustes, &remoto)?;
    let hash = transporte::sha256_local(&nuevo)?;
    if hash != esperado {
        anyhow::bail!("la copia bajada no coincide con el `.exe` del taller ({hash} != {esperado})");
    }
    let previo = con_sufijo(&destino, ".prev");
    if destino.is_file() { std::fs::rename(&destino, &previo)?; }
    std::fs::rename(&nuevo, &destino)?;
    Ok(format!(
        "app {id}: {} de {tamano} bytes instalado en {} (hash verificado, sin abrir la ventana)",
        gui.binario, destino.display()
    ))
}

fn orden_build(cli: &AppCli, target_dir: &str) -> String {
    let mut partes: Vec<String> = vec![
        XWIN_CACHE.to_owned(), "cargo".into(), "xwin".into(), "build".into(), "--release".into(),
        "--target".into(), TARGET.into(), "--target-dir".into(), cita(target_dir),
    ];
    if let Some(paquete) = &cli.paquete { partes.push("-p".into()); partes.push(cita(paquete)); }
    partes.push("--bin".into());
    partes.push(cita(&cli.binario));
    if let Some(prepath) = &cli.prepath {
        partes.insert(0, format!("PATH={}:$PATH", prepath.trim_end_matches('/')));
    }
    for extra in &cli.env {
        // `K=V` sin comillas de shell: solo se acepta la forma simple, para no inyectar sintaxis.
        if !extra.contains(' ') && extra.contains('=') {
            partes.insert(0, extra.clone());
        }
    }
    partes.join(" ")
}

fn con_sufijo(ruta: &std::path::Path, sufijo: &str) -> PathBuf {
    // Añadir al `OsString`, nunca `with_extension` (que borra el `.exe`).
    let mut nombre = ruta.file_name().map_or_else(|| "binario".into(), |n| n.to_os_string());
    nombre.push(sufijo);
    ruta.with_file_name(nombre)
}

/// Lanza el binario con `--version` y devuelve su primera línea.
fn probar(ruta: &std::path::Path) -> anyhow::Result<String> {
    let salida = Command::new(ruta).arg("--version").output()
        .map_err(|e| anyhow::anyhow!("no se pudo ejecutar {}: {e}", ruta.display()))?;
    let texto = String::from_utf8_lossy(&salida.stdout);
    let linea = texto.lines().next().unwrap_or("").trim().to_owned();
    if !salida.status.success() || linea.is_empty() {
        anyhow::bail!("{} no contestó `--version` (código {:?})", ruta.display(), salida.status.code());
    }
    Ok(linea)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn cli() -> AppCli {
        AppCli {
            binario: "coolify-manager".into(),
            instalado: "C:/Users/ejemplo/bin/coolify-manager.exe".into(),
            paquete: Some("coolify-manager".into()),
            prepath: Some("/usr/lib/llvm-18/bin".into()),
            env: vec!["SQLX_OFFLINE=true".into()],
        }
    }

    #[test]
    fn el_build_lleva_target_paquete_binario_y_prepath() {
        let orden = orden_build(&cli(), "/var/tmp/glory-target/coolify-manager-rs");
        assert!(orden.contains("--target x86_64-pc-windows-msvc"), "{orden}");
        assert!(orden.contains("--target-dir '/var/tmp/glory-target/coolify-manager-rs'"), "{orden}");
        assert!(orden.contains("-p 'coolify-manager'"), "{orden}");
        assert!(orden.contains("--bin 'coolify-manager'"), "{orden}");
        assert!(orden.contains("PATH=/usr/lib/llvm-18/bin:$PATH"), "{orden}");
        assert!(orden.ends_with("--bin 'coolify-manager'"), "{orden}");
        assert!(orden.contains("SQLX_OFFLINE=true"), "{orden}");
    }

    #[test]
    fn los_sufijos_conservan_el_exe() {
        let ruta = PathBuf::from("C:/Users/ejemplo/bin/coolify-manager.exe");
        assert_eq!(con_sufijo(&ruta, ".nuevo"), PathBuf::from("C:/Users/ejemplo/bin/coolify-manager.exe.nuevo"));
        assert_eq!(con_sufijo(&ruta, ".prev"), PathBuf::from("C:/Users/ejemplo/bin/coolify-manager.exe.prev"));
    }
}
