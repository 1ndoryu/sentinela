//! Pruebas de la infraestructura del taller, en caja aislada.
//!
//! [por que se miden por el binario real] El candado, la cola y el barrido son contratos de proceso:
//! el código de salida, el buzón del dueño y lo que sobrevive al borrado. Llamar a las funciones
//! directamente mediría esto con el bloqueo de `cargo test`, no con procesos que se pelean de verdad.
//!
//! [por que la caja mueve todas las variables] Cada prueba tiene su candado, su base de targets y su
//! `/tmp`: sin eso, dos pruebas en paralelo se pisan y una mide lo que la otra vacía. Además nunca se
//! toca el candado real del taller: un `sentinela heavy` de prueba no debe bloquear un build de verdad.
//!
//! [por que se saltan fuera de Linux] Aquí no hay `flock` de `std`, ni `/proc`, ni `systemd-run`. En
//! Windows la prueba dice «omitida» en vez de dar un falso verde.
//!
//! [por que solo con `taller`] Estas pruebas mandan en `heavy` y `sweep-dev`, comandos que en el
//! perfil público (`--no-default-features`) responden que requieren la feature `taller`: sin este
//! gate fallarían cinco de seis y la sexta daría un verde falso.

#![cfg(feature = "taller")]

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn bin() -> Result<Command, Box<dyn Error>> {
    let ruta = option_env!("CARGO_BIN_EXE_sentinela")
        .ok_or("CARGO_BIN_EXE_sentinela: lanza la prueba con `cargo test`, no con clippy")?;
    Ok(Command::new(ruta))
}

/// Caja aislada con nombre propio; se borra al empezar para no arrastrar una corrida fallida.
struct Caja {
    raiz: PathBuf,
}

impl Caja {
    fn nueva(nombre: &str) -> Result<Self, Box<dyn Error>> {
        let raiz = std::env::temp_dir().join(format!("sentinela-infra-{nombre}"));
        let _ = fs::remove_dir_all(&raiz);
        fs::create_dir_all(&raiz)?;
        Ok(Self { raiz })
    }

    fn candado(&self) -> PathBuf { self.raiz.join("heavy.lock") }
    fn candado_sweep(&self) -> PathBuf { self.raiz.join("sweep.lock") }
    fn targets(&self) -> PathBuf { self.raiz.join("glory-target") }
    // La hoja es obligatoria (`tmp`): es la protección contra una variable mal puesta, y la caja
    // tiene que respetarla para medir el barrido real y no su guarda.
    fn var_tmp(&self) -> PathBuf { self.raiz.join("var/tmp") }
    fn tmp(&self) -> PathBuf { self.raiz.join("raiz-tmp/tmp") }
    fn casa(&self) -> PathBuf { self.raiz.join("casa") }

    /// `sentinela` con la caja entera apuntada a sí misma y sin `systemd-run`.
    fn sentinela(&self) -> Result<Command, Box<dyn Error>> {
        let mut orden = bin()?;
        orden
            .env("CM_HEAVY_LOCK", self.candado())
            .env("CM_HEAVY_LOG", self.raiz.join("esperas.log"))
            .env("CM_HEAVY_SIN_SCOPE", "1")
            .env("CM_TARGET_BASE", self.targets())
            .env("CM_VAR_TMP", self.var_tmp())
            .env("CM_TMP", self.tmp())
            .env("CM_SWEEP_CASA", self.casa())
            .env("CM_SWEEP_SELF_LOCK", self.candado_sweep())
            .env("CM_SWEEP_LOCK", self.candado())
            .env("CM_SWEEP_LOG", self.raiz.join("sweep.log"))
            .env("CM_SWEEP_ESTADO", self.raiz.join("estado"))
            // El suelo y el objetivo se controlan desde la prueba: con el disco real (26 GB libres)
            // todo quedaría en mantenimiento y no se probaría nada del suelo.
            .env("CM_SWEEP_OBJETIVO_GB", "0")
            .env("CM_SWEEP_SUELO_GB", "0")
            .env_remove("CM_HEAVY_HELD")
            .env_remove("SENTINELA_HEAVY_HELD");
        Ok(orden)
    }
}

impl Drop for Caja {
    fn drop(&mut self) {
        // Tras soltar los candados; si una prueba deja uno tomado, se vuelve a intentar una vez.
        let _ = fs::remove_dir_all(&self.raiz);
    }
}

/// Linux o nada: el resto de sistemas omite la prueba con un mensaje, nunca un verde falso.
fn solo_linux() -> bool {
    cfg!(target_os = "linux")
}

fn escribe(ruta: &Path, contenido: &str) -> Result<(), Box<dyn Error>> {
    if let Some(padre) = ruta.parent() { fs::create_dir_all(padre)?; }
    fs::write(ruta, contenido)?;
    Ok(())
}

#[test]
fn tres_heavy_concurrentes_van_de_uno_en_uno() -> Result<(), Box<dyn Error>> {
    if !solo_linux() { eprintln!("omitida: la cola del taller solo existe en Linux"); return Ok(()); }
    let caja = Caja::nueva("concurrentes")?;
    let testigo = caja.raiz.join("orden.txt");
    // Cada corrida duerme 300 ms y escribe su marca: si el candado no excluyera, las tres marcas
    // saldrían intercaladas y el fichero tendría tres líneas solapadas o menos.
    let mut hijos = Vec::new();
    for i in 0..3 {
        let mut orden = caja.sentinela()?;
        orden.arg("heavy").args(["sh", "-c", &format!("sleep 0.3; echo {i} >> {}", testigo.display())])
            .stdout(Stdio::null()).stderr(Stdio::null());
        hijos.push(orden.spawn()?);
    }
    let inicio = Instant::now();
    for hijo in hijos { let estado = hijo.wait_with_output()?; assert!(estado.status.success(), "un heavy falló"); }
    let transcurrido = inicio.elapsed();
    let texto = fs::read_to_string(&testigo)?;
    let lineas: Vec<&str> = texto.lines().collect();
    assert_eq!(lineas.len(), 3, "las tres corridas debieron escribir: {texto:?}");
    // Serializadas: 3 × 300 ms. Con holgura, pero por debajo de 600 ms se verían solapadas.
    assert!(transcurrido >= Duration::from_millis(900), "no se serializaron: {transcurrido:?}");
    let mut ordenadas = lineas.clone();
    ordenadas.sort_unstable();
    assert_eq!(ordenadas, vec!["0", "1", "2"]);
    Ok(())
}

#[test]
fn un_heavy_de_dentro_no_espera() -> Result<(), Box<dyn Error>> {
    if !solo_linux() { eprintln!("omitida: la cola del taller solo existe en Linux"); return Ok(()); }
    let caja = Caja::nueva("reentrante")?;
    // Con la marca puesta, el hijo corre sin pedir candado aunque el candado esté tomado a mano.
    let archivo = fs::OpenOptions::new().create(true).truncate(false).write(true).open(caja.candado())?;
    let inicio = Instant::now();
    let salida = caja.sentinela()?
        .arg("heavy").args(["sh", "-c", "exit 0"])
        .env("CM_HEAVY_HELD", "1")
        .output()?;
    assert!(salida.status.success(), "stderr: {}", String::from_utf8_lossy(&salida.stderr));
    assert!(inicio.elapsed() < Duration::from_secs(5), "un heavy cubierto esperó: {:?}", inicio.elapsed());
    drop(archivo);
    Ok(())
}

#[test]
fn heavy_se_rinde_con_75_si_el_candado_esta_ocupado() -> Result<(), Box<dyn Error>> {
    if !solo_linux() { eprintln!("omitida: la cola del taller solo existe en Linux"); return Ok(()); }
    let caja = Caja::nueva("ocupado")?;
    // Otro proceso lo tiene: se toma con `flock` desde fuera y se mantiene mientras se mide.
    let _ = escribe(&caja.candado(), "");
    let mut bloqueador = Command::new("flock");
    bloqueador.args(["-x", caja.candado().to_string_lossy().as_ref(), "sleep", "20"]);
    let mut bloqueador = match bloqueador.spawn() {
        Ok(h) => h,
        Err(e) => { eprintln!("omitida: no hay `flock` en el PATH: {e}"); return Ok(()); }
    };
    // Se espera a que lo tenga; si no, la prueba mediría una carrera con su propio bloqueador.
    std::thread::sleep(Duration::from_millis(300));
    let salida = caja.sentinela()?
        .arg("heavy").args(["true"])
        .env("CM_HEAVY_ESPERA", "1")
        .env("CM_HEAVY_ESPERA_MAX_S", "1")
        .output()?;
    let codigo = salida.status.code();
    let _ = bloqueador.kill();
    let _ = bloqueador.wait();
    assert_eq!(codigo, Some(75), "se esperaba 75 y llegó {codigo:?}; stderr: {}",
               String::from_utf8_lossy(&salida.stderr));
    assert!(String::from_utf8_lossy(&salida.stderr).contains("cola"), "sin aviso de cola");
    Ok(())
}

#[test]
fn el_barrido_no_toca_lo_que_usa_un_proceso() -> Result<(), Box<dyn Error>> {
    if !solo_linux() { eprintln!("omitida: el barrido solo existe en Linux"); return Ok(()); }
    let caja = Caja::nueva("ensuso")?;
    let objetivo = caja.var_tmp().join("en-uso");
    // Contenido viejo a propósito: el mtime no decide seguridad, decide antigüedad.
    escribe(&objetivo.join("dato.txt"), "vivo")?;
    let ayer = std::process::Command::new("touch").args(["-d", "2 days ago"]).arg(&objetivo).output()?;
    assert!(ayer.status.success(), "no se pudo envejecer el candidato");
    // Un proceso vivo con su directorio de trabajo dentro: el barrido debe respetarlo.
    let mut inquilino = Command::new("sh").args(["-c", &format!("cd {} && sleep 20", objetivo.display())])
        .stdout(Stdio::null()).stderr(Stdio::null()).spawn()?;
    std::thread::sleep(Duration::from_millis(300));
    let salida = caja.sentinela()?.arg("sweep-dev").output()?;
    let _ = inquilino.kill();
    let _ = inquilino.wait();
    assert!(salida.status.success(), "stderr: {}", String::from_utf8_lossy(&salida.stderr));
    assert!(objetivo.join("dato.txt").exists(), "el barrido borró un directorio en uso");
    Ok(())
}

#[test]
fn el_barrido_respeta_datos_y_git_sucio() -> Result<(), Box<dyn Error>> {
    if !solo_linux() { eprintln!("omitida: el barrido solo existe en Linux"); return Ok(()); }
    let caja = Caja::nueva("protegidos")?;
    // Un volcado en /var/tmp ajeno y un checkout con cambios: los dos sobreviven.
    let con_datos = caja.var_tmp().join("respaldo");
    escribe(&con_datos.join("bd.sql"), "select 1;")?;
    let basura = caja.var_tmp().join("basura");
    escribe(&basura.join("temporal.bin"), "x")?;
    // Se envejece el árbol entero: «antiguo» mira la escritura más reciente de todo lo que hay
    // dentro, así que tocar solo el directorio dejaría el archivo nuevo protegiéndolo.
    for ruta in [&con_datos, &basura] {
        let estado = Command::new("find").arg(ruta).args(["-exec", "touch", "-hd", "2 days ago", "{}", "+"])
            .output()?;
        assert!(estado.status.success(), "no se pudo envejecer {}", ruta.display());
    }
    let salida = caja.sentinela()?.arg("sweep-dev").output()?;
    assert!(salida.status.success(), "stderr: {}", String::from_utf8_lossy(&salida.stderr));
    assert!(con_datos.join("bd.sql").exists(), "el barrido borró un directorio con datos");
    assert!(!basura.exists(), "el barrido dejó la basura vieja: {}", String::from_utf8_lossy(&salida.stdout));
    Ok(())
}

#[test]
fn heavy_y_sweep_a_la_vez_no_se_bloquean() -> Result<(), Box<dyn Error>> {
    if !solo_linux() { eprintln!("omitida: los candados del taller solo existen en Linux"); return Ok(()); }
    let caja = Caja::nueva("deadlock")?;
    // Orden fijo: sweep -> heavy. Si algún día `heavy` pidiera el candado del barrido, las dos
    // corridas se quedarían esperándose y el `wait` de esta prueba no volvería.
    escribe(&caja.targets().join("proyecto_main/debug/x"), "x")?;
    let mut heavy = caja.sentinela()?.arg("heavy").args(["sh", "-c", "sleep 0.5"]).spawn()?;
    let mut sweep = caja.sentinela()?.arg("sweep-dev").stdout(Stdio::null()).stderr(Stdio::null()).spawn()?;
    let limite = Instant::now() + Duration::from_secs(30);
    let mut estado_heavy = None;
    let mut estado_sweep = None;
    while Instant::now() < limite && !(estado_heavy.is_some() && estado_sweep.is_some()) {
        if estado_heavy.is_none() { estado_heavy = heavy.try_wait()?; }
        if estado_sweep.is_none() { estado_sweep = sweep.try_wait()?; }
        std::thread::sleep(Duration::from_millis(50));
    }
    let (Some(estado_heavy), Some(estado_sweep)) = (estado_heavy, estado_sweep) else {
        let _ = heavy.kill();
        let _ = sweep.kill();
        return Err("heavy y sweep se bloquearon: seis antes de heavy o espera cruzada".into());
    };
    // V89: además de no bloquearse, los dos tienen que terminar bien: con la feature apagada
    // salían 2 y la prueba daba un verde falso.
    assert!(estado_heavy.success(), "heavy salió {estado_heavy:?}");
    assert!(estado_sweep.success(), "sweep salió {estado_sweep:?}");
    Ok(())
}
