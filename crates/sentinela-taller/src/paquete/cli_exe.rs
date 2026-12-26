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
use std::time::Instant;

use super::cargo::Plan;
use crate::cita::cita;
use crate::config::{self, Ajustes};
use crate::contexto::Contexto;
use crate::ficha::{AppCli, Ficha};
use crate::rutas::Rutas;
use crate::transporte;

use crate::ciclo::{Informe, validar};

/// Triple del build cruzado: sin `--target` `cargo xwin` compila para Linux en silencio.
const TARGET: &str = "x86_64-pc-windows-msvc";
const XWIN_CACHE: &str = "XWIN_CACHE_DIR=$HOME/.local/share/cargo-xwin";

/// `sentinela app <id>` cuando la ficha declara `appCli`.
pub fn ejecutar(ctx: &Contexto, id: &str) -> Informe {
    let inicio = Instant::now();
    let informe = match intentar(ctx, id) {
        Ok(resumen) => Informe::ok(resumen),
        Err(e) => Informe::mal(format!("app {id}: {e}")),
    };
    registrar_app(id, informe.codigo == 0, inicio.elapsed().as_secs());
    informe
}

/// Fila `app` en `motores.log` (SG-85/SG-167): `uso --motores` ve también los `.exe` de `cli_exe`.
fn registrar_app(id: &str, ok: bool, duracion_s: u64) {
    crate::uso::registrar_motor("66", id, "app", if ok { "ok" } else { "error" }, duracion_s, 0, 0, 0.0);
}

fn intentar(ctx: &Contexto, id: &str) -> anyhow::Result<String> {
    let ficha = ctx.ficha(id)?;
    let cli = ficha.app_cli.as_ref()
        .ok_or_else(|| anyhow::anyhow!("la ficha no declara appCli"))?;
    validar(ctx, ficha)?;
    let ajustes = config::ajustes()?;
    asegurar_replica(ctx, ficha)?;
    let rutas = ctx.rutas(ficha, &ctx.rama(ficha));
    let destino = PathBuf::from(&cli.instalado);

    compilar_exe(ctx, &ajustes, id, ficha, cli, &rutas)?;
    let remoto = remoto_de(&rutas, &cli.binario);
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
    let inicio = Instant::now();
    let informe = match intentar_gui(ctx, id) {
        Ok(resumen) => Informe::ok(resumen),
        Err(e) => Informe::mal(format!("app {id}: {e}")),
    };
    registrar_app(id, informe.codigo == 0, inicio.elapsed().as_secs());
    informe
}

fn intentar_gui(ctx: &Contexto, id: &str) -> anyhow::Result<String> {
    let ficha = ctx.ficha(id)?;
    let gui = ficha.app_gui.as_ref()
        .ok_or_else(|| anyhow::anyhow!("la ficha no declara appGui"))?;
    validar(ctx, ficha)?;
    let ajustes = config::ajustes()?;
    asegurar_replica(ctx, ficha)?;
    let rutas = ctx.rutas(ficha, &ctx.rama(ficha));
    let destino = PathBuf::from(&gui.instalado);
    // Front previo si la ficha declara comandos.build (el plugin empotra su dist).
    if let Some(build) = ficha.comandos.get("build").map(|s| s.trim()).filter(|s| !s.is_empty()) {
        let interno = format!(
            "{}cd {} && {}",
            crate::comandos::PATH_NODE,
            cita(&rutas.dir_remoto.replace("~/", "$HOME/")),
            cita(build),
        );
        let completo = format!("bash -lc {}", cita(&interno));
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
    compilar_exe(ctx, &ajustes, id, ficha, &como_cli, &rutas)?;
    let remoto = remoto_de(&rutas, &gui.binario);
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
    format!("{}{}", crate::comandos::SIN_RUSTC_WRAPPER, partes.join(" "))
}

/// Ruta del `.exe` compilado en el taller para esta rama.
fn remoto_de(rutas: &Rutas, binario: &str) -> String {
    format!("{}/{TARGET}/release/{binario}.exe", rutas.target.trim_end_matches('/'))
}

/// Sin la réplica al día, `app` compila en la 66 un árbol viejo (SG-172).
fn asegurar_replica(ctx: &Contexto, ficha: &Ficha) -> anyhow::Result<()> {
    let mutagen = ctx.taller.mutagen.clone()
        .ok_or_else(|| anyhow::anyhow!("config.toml no declara [sync] binario (Mutagen)"))?;
    let raiz = ctx.raiz(ficha);
    crate::mutagen::asegurar(&mutagen, &ficha.id, &raiz, &ctx.taller.ignores_sync(&ficha.id), &ctx.ajustes)?;
    Ok(())
}

/// Compila el `.exe` en la 66 o, si `cm-heavy` está ocupado, en el pool (SG-167).
fn compilar_exe(
    ctx: &Contexto, ajustes: &Ajustes, id: &str, ficha: &Ficha, cli: &AppCli, rutas: &Rutas,
) -> anyhow::Result<()> {
    let orden = orden_build(cli, &rutas.target);
    let dir = rutas.dir_remoto.replace("~/", "$HOME/");
    let completo = format!("cd {} && cm-heavy bash -lc {}", cita(&dir), cita(&orden));
    let sonda = format!("cd {} && CM_HEAVY_SIN_ESPERA=1 cm-heavy bash -lc {}", cita(&dir), cita(&orden));
    let codigo = transporte::correr_heredando(ajustes, &sonda)?;
    if codigo == 76 {
        eprintln!("[app {id}] cm-heavy ocupado; compilo el .exe en el pool sin esperar la cola");
        if compilar_en_pool(ctx, id, ficha, cli, rutas) && transporte::existe(ajustes, &remoto_de(rutas, &cli.binario))? {
            return Ok(());
        }
        eprintln!("[app {id}] pool no disponible; vuelvo a compilar en la 66 (en cola)");
        let codigo = transporte::correr_heredando(ajustes, &completo)?;
        if codigo != 0 {
            anyhow::bail!("el build del `.exe` salió con {codigo} (revisa la salida de arriba)");
        }
    } else if codigo == 75 {
        let codigo = transporte::correr_heredando(ajustes, &completo)?;
        if codigo != 0 {
            anyhow::bail!("el build del `.exe` salió con {codigo} (revisa la salida de arriba)");
        }
    } else if codigo != 0 {
        anyhow::bail!("el build del `.exe` salió con {codigo} (revisa la salida de arriba)");
    }
    let remoto = remoto_de(rutas, &cli.binario);
    if !transporte::existe(ajustes, &remoto)? {
        anyhow::bail!("el build terminó pero no dejó {remoto}");
    }
    Ok(())
}

/// Plan de overflow para `cargo xwin`: sin `--target-dir` (lo pone `CARGO_TARGET_DIR` en `orden_remota`).
fn plan_pool(id: &str, raiz: PathBuf, rutas: Rutas, cli: &AppCli) -> Plan {
    let mut args = vec![
        "xwin".to_owned(), "build".to_owned(), "--release".to_owned(),
        "--target".to_owned(), TARGET.to_owned(),
    ];
    if let Some(paquete) = &cli.paquete { args.push("-p".to_owned()); args.push(paquete.clone()); }
    args.push("--bin".to_owned());
    args.push(cli.binario.clone());
    let env = cli.env.iter().filter(|e| !e.contains(' ') && e.contains('=')).cloned().collect();
    let prepath = cli.prepath.iter().cloned().collect();
    Plan {
        id: id.to_owned(), raiz, rutas, args, env, prepath,
        nombre_bd: None, base_bd: None, semilla: None, stall_s: None,
    }
}

/// Desborda `cargo xwin` al pool y baja el `.exe` a la 66; `false` si el pool no pudo.
fn compilar_en_pool(ctx: &Contexto, id: &str, ficha: &Ficha, cli: &AppCli, rutas: &Rutas) -> bool {
    let plan = plan_pool(id, ctx.raiz(ficha), rutas.clone(), cli);
    if !matches!(crate::overflow::despachar(ctx, &plan, ""), Some(Ok(0))) { return false; }
    crate::escritorio::descargar_exe_colab(ctx, id, rutas, &cli.binario)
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

    fn rutas() -> Rutas {
        Rutas {
            dir_remoto: "~/taller/glory-harness".into(),
            dir_logs: "~/taller/_logs/glory-harness".into(),
            target: "/var/tmp/glory-target/glory-harness_main".into(),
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
        assert!(orden.starts_with("RUSTC_WRAPPER="), "{orden}");
    }

    #[test]
    fn el_pool_lleva_xwin_sin_target_dir_y_con_env_y_prepath() {
        let plan = plan_pool("glory-harness", PathBuf::from("/area/glory-harness"), rutas(), &cli());
        assert_eq!(plan.args.first().map(String::as_str), Some("xwin"));
        assert!(plan.args.contains(&"--target".to_owned()));
        assert!(!plan.args.iter().any(|a| a == "--target-dir"));
        assert_eq!(plan.env, vec!["SQLX_OFFLINE=true"]);
        assert_eq!(plan.prepath, vec!["/usr/lib/llvm-18/bin"]);
        assert_eq!(plan.rutas.target, "/var/tmp/glory-target/glory-harness_main");
    }

    #[test]
    fn la_corrida_de_app_deja_fila_en_motores_log() {
        let dir = std::env::temp_dir().join(format!("sentinela-cli-exe-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("caja temporal");
        let ruta = dir.join("motores.log");
        let previo = std::env::var_os("SENTINELA_MOTORES_LOG");
        std::env::set_var("SENTINELA_MOTORES_LOG", &ruta);
        registrar_app("glory-harness", true, 3);
        let texto = std::fs::read_to_string(&ruta).unwrap_or_default();
        match previo {
            Some(v) => std::env::set_var("SENTINELA_MOTORES_LOG", v),
            None => std::env::remove_var("SENTINELA_MOTORES_LOG"),
        }
        let _ = std::fs::remove_dir_all(&dir);
        assert!(texto.contains("\t66\tglory-harness\tapp\tok\t3\t"), "{texto}");
    }

    #[test]
    fn los_sufijos_conservan_el_exe() {
        let ruta = PathBuf::from("C:/Users/ejemplo/bin/coolify-manager.exe");
        assert_eq!(con_sufijo(&ruta, ".nuevo"), PathBuf::from("C:/Users/ejemplo/bin/coolify-manager.exe.nuevo"));
        assert_eq!(con_sufijo(&ruta, ".prev"), PathBuf::from("C:/Users/ejemplo/bin/coolify-manager.exe.prev"));
    }
}
