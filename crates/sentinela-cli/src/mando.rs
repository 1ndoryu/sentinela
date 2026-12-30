/*! Subcomandos de mando del taller: `up`, `stop`, `status`, `logs`, `open`, `permanente`,
`publicar-host`.

[por que viven en la CLI y no en `sentinela-taller`] El crate del taller sabe hacer cada verbo pero
no sabe de `clap`; aquí solo se traduce la línea de órdenes a sus tipos y se imprime el `Informe`.
Mantener el contrato en un sitio deja las dos mitades probables por separado.

[por que todo devuelve un código] Un `status` que no puede preguntar sale con 2, distinto de «está
parado» (0) y de «está en deriva» (2): el gate y el tablero deciden por el número, no por el texto. */

use std::path::PathBuf;
mod scripts;
pub mod bloqueo;
#[cfg(feature = "taller")]
pub mod instalar;
pub mod preparar;
use scripts::{aviso_script_cargo_colab, bloqueo_builds_manual, bloqueo_script, bloqueo_xwin_cargo, bloqueos_colab};

use sentinela_taller::ciclo::{self, arranque, Informe};
use sentinela_taller::contexto::Contexto;

/// Abre el contexto y, si falla, lo dice con el código de «no se pudo ejecutar».
use crate::lectura::{bloqueo_run, es_ligero};
pub(crate) use crate::lectura::{binario_base, contiene_token, segmentos_shell};

fn contexto(area: &Option<String>) -> Result<Contexto, i32> {
    match Contexto::nuevo(area.as_ref().map(PathBuf::from).as_deref()) {
        Ok(c) => Ok(c),
        Err(e) => {
            eprintln!("sentinela: {e}");
            Err(2)
        }
    }
}

/// Imprime el informe y devuelve su código.
fn imprimir(informe: Informe) -> i32 {
    if informe.codigo == 0 { println!("{}", informe.resumen); } else { eprintln!("{}", informe.resumen); }
    informe.codigo
}

/// Opciones de `up`, tal como llegan de `clap`.
#[derive(Debug, Clone, Default)]
pub struct UpArgs {
    pub id: String,
    pub bd: bool,
    pub sin_bd: bool,
    pub dev: bool,
    pub build: bool,
    pub permanente: Option<bool>,
    pub solo_tunel: bool,
    pub sin_compilar: bool,
    pub forzar_build: bool,
    pub area: Option<String>,
}

pub fn up(a: &UpArgs) -> i32 {
    let ctx = match contexto(&a.area) { Ok(c) => c, Err(c) => return c };
    let op = arranque::Opciones {
        bd: a.bd, sin_bd: a.sin_bd, dev: a.dev, build: a.build,
        permanente: a.permanente, solo_tunel: a.solo_tunel,
        sin_compilar: a.sin_compilar, forzar_build: a.forzar_build,
    };
    imprimir(arranque::ejecutar(&ctx, &a.id, &op))
}

pub fn stop(id: &str, area: &Option<String>) -> i32 {
    match contexto(area) {
        Ok(ctx) => imprimir(ciclo::mando::stop(&ctx, id)),
        Err(c) => c,
    }
}

/// `precalentar [proyecto|--todos] [--instalar-cron]` (SG-65).
pub fn precalentar(proyecto: Option<&str>, todos: bool, instalar_cron: bool, area: &Option<String>) -> i32 {
    match contexto(area) {
        Ok(ctx) => imprimir(sentinela_taller::ciclo::precalentar::ejecutar(&ctx, proyecto, todos, instalar_cron)),
        Err(c) => c,
    }
}

/// `stop --ociosos` (SG-65).
pub fn stop_ociosos(area: &Option<String>) -> i32 {
    match contexto(area) {
        Ok(ctx) => imprimir(sentinela_taller::ciclo::mando::parar_ociosos(&ctx)),
        Err(c) => c,
    }
}

pub fn status(id: Option<&str>, con_ignorados: bool, area: &Option<String>, reparar: bool) -> i32 {
    match contexto(area) {
        Ok(ctx) => imprimir(ciclo::mando::status(&ctx, id, con_ignorados, reparar)),
        Err(c) => c,
    }
}

pub fn logs(id: &str, lineas: usize, area: &Option<String>) -> i32 {
    match contexto(area) {
        Ok(ctx) => imprimir(ciclo::mando::logs(&ctx, id, lineas)),
        Err(c) => c,
    }
}

pub fn open(id: &str, area: &Option<String>) -> i32 {
    match contexto(area) {
        Ok(ctx) => imprimir(ciclo::mando::open(&ctx, id)),
        Err(c) => c,
    }
}

pub fn permanente(id: &str, valor: Option<bool>, area: &Option<String>) -> i32 {
    match contexto(area) {
        Ok(ctx) => imprimir(ciclo::mando::permanente(&ctx, id, valor)),
        Err(c) => c,
    }
}

/// `app <id>`: el `.exe` de Windows de una app de escritorio.
pub fn app(id: &str, area: &Option<String>) -> i32 {
    match contexto(area) {
        // Un `.exe` de consola se prueba con `--version`; una app Tauri, con su sha256.
        Ok(ctx) if ctx.ficha(id).is_ok_and(|f| f.app_gui.is_some()) => {
            imprimir(sentinela_taller::cli_exe::ejecutar_gui(&ctx, id))
        }
        Ok(ctx) if ctx.ficha(id).is_ok_and(|f| f.app_cli.is_some()) => {
            imprimir(sentinela_taller::cli_exe::ejecutar(&ctx, id))
        }
        Ok(ctx) => imprimir(sentinela_taller::escritorio::ejecutar(&ctx, id)),
        Err(c) => c,
    }
}

/// `sentinela taller cambiar-host <alias> [--modo ...]`.
pub fn cambiar_host(alias: &str, modo: &str, sin_mutagen: bool, area: &Option<String>) -> i32 {
    let opciones = sentinela_taller::host::Opciones {
        alias, modo, tocar_mutagen: !sin_mutagen, area: area.as_deref(),
    };
    match sentinela_taller::host::cambiar(&opciones) {
        Ok(resumen) => { println!("{resumen}"); 0 }
        Err(e) => { eprintln!("sentinela: {e}"); 2 }
    }
}

/// `artefactos [--json]`: quién consume el artefacto de otro y si está al día.
pub fn artefactos(json: bool, area: &Option<String>) -> i32 {
    let ctx = match contexto(area) { Ok(c) => c, Err(c) => return c };
    let (codigo, texto) = sentinela_taller::artefactos::ejecutar(&ctx, json);
    if codigo == 0 { println!("{texto}"); } else { eprintln!("{texto}"); }
    codigo
}

/// `puertos [--json]`: mapa del área, colisiones, deriva de `.env` y quién ocupa cada puerto.
pub fn puertos(json: bool, area: &Option<String>) -> i32 {
    let ctx = match contexto(area) { Ok(c) => c, Err(c) => return c };
    let (codigo, texto) = sentinela_taller::puertos::ejecutar(&ctx, json);
    if codigo == 0 { println!("{texto}"); } else { eprintln!("{texto}"); }
    codigo
}

/// `cargo <args…>`: compila en el taller con el entorno del taller y devuelve su código tal cual.
/// Con `en_head`, ejecuta cargo en un worktree limpio de HEAD sin tocar el árbol sucio.
pub fn cargo(args: &[String], env: &[String], prepath: &[String], proyecto: &Option<String>, area: &Option<String>, en_head: bool) -> i32 {
    if let Some(msg) = bloqueo_xwin_cargo(args, proyecto, area) { eprintln!("{msg}"); return 75; }
    if en_head { return cargo_en_head(args, env, prepath); }
    let ctx = match contexto(area) { Ok(c) => c, Err(c) => return c };
    if let Err(e) = ctx.exigir_taller() {
        eprintln!("sentinela: {e}");
        return 2;
    }
    let op = sentinela_taller::cargo::Opciones {
        proyecto: proyecto.clone(),
        env: env.to_vec(),
        prepath: prepath.to_vec(),
        local_ram: false,
        stall_s: None,
    };
    sentinela_taller::cargo::ejecutar(&ctx, &op, args)
}

/// `--en-head`: valida HEAD en un worktree temporal, sin tocar el árbol de trabajo sucio.
fn cargo_en_head(args: &[String], env: &[String], prepath: &[String]) -> i32 {
    let (_, _, args) = sentinela_taller::paquete::cargo::partir_completa(args);
    if args.is_empty() {
        eprintln!("sentinela cargo --en-head: falta el subcomando (p. ej. check, test, build)");
        return 64;
    }
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let wt = match sentinela_base::worktree::crear_en_head(&cwd) {
        Ok(w) => w,
        Err(e) => { eprintln!("sentinela: {e}"); return 2; }
    };
    if cfg!(windows) {
        let mut tokens = vec!["cargo".to_owned()];
        tokens.extend(args.clone());
        if let Some(b) = sentinela_base::guardia::evaluar_pesado_local(&tokens, Some(&cwd)) {
            eprintln!("guardia: {}. Usa: {}", b.motivo, b.sugerencia);
            return 75;
        }
    }
    match sentinela_base::worktree::ejecutar(&wt, "cargo", &args, env, prepath) {
        Ok(codigo) => codigo,
        Err(e) => { eprintln!("sentinela: {e}"); 2 }
    }
}

/// `audit [--proyecto <id>] [--json] [--fresco]`: vulnerabilidades de las dependencias.
pub fn audit(proyecto: &Option<String>, json: bool, fresco: bool, area: &Option<String>, reglas: bool) -> i32 {
    let ctx = match contexto(area) { Ok(c) => c, Err(c) => return c };
    // SG-128: telemetria de reglas en local (sin taller): disparos y supresiones contadas.
    if reglas { return sentinela_taller::audit::telemetria_reglas(&ctx, proyecto.as_deref(), json); }
    sentinela_taller::audit::ejecutar(&ctx, &sentinela_taller::audit::Opciones {
        proyecto: proyecto.clone(), json, fresco,
    })
}

/// Opciones de `publicar-host`.
#[derive(Debug, Clone, Default)]
pub struct PublicarArgs {
    pub host: String,
    pub puerto: Option<u16>,
    pub proyecto: Option<String>,
    pub copiar_acceso: Option<String>,
    pub repuntar: bool,
    pub aplicar: bool,
    pub area: Option<String>,
}

/// Opciones de `sentinela run` (agrupadas por `parametros-excesivos`, SG-202 P3).
#[derive(Debug, Clone, Default)]
pub struct RunArgs {
    pub comando: Vec<String>,
    pub colab: bool,
    pub colab_gpu: bool,
    pub stall_s: Option<u64>,
    pub espera_s: Option<u64>,
    pub salida: Option<String>,
    pub proyecto: Option<String>,
    pub area: Option<String>,
    pub solo_subir: bool,
    pub traer: Vec<String>,
}

/// Nombre del proyecto desde el directorio actual (sin `.git`, sirve en cualquier repo).
fn proyecto_actual() -> String {
    std::env::current_dir().ok()
        .and_then(|d| d.canonicalize().ok())
        .and_then(|d| d.file_name().map(|n| n.to_string_lossy().into_owned()))
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "proyecto".to_owned())
}

/// `sentinela run <cmd...>`: el único canal para un comando pesado puntual (§3.13).
///
/// En el taller ejecuta bajo `cm-heavy` (y por tanto bajo su candado y su `taller.slice`); en el
/// portátil sincroniza la réplica de Mutagen del proyecto y lanza la misma orden por `ssh`. Un
/// comando pesado lanzado a mano no tiene ni la cola ni el techo de disco, y ese es el fallo que
/// este verbo existe para evitar.
/// Binarios de lectura pura que no deben esperar el candado Rust (`cm-heavy`).
pub fn run(a: &RunArgs) -> i32 {
    let comando = &a.comando;
    let (colab, colab_gpu, solo_subir) = (a.colab, a.colab_gpu, a.solo_subir);
    // SG-76: `--stall-s` del llamante manda sobre `[overflow] stall_s` sin tocar perfiles.
    if let Some(n) = a.stall_s.filter(|n| *n > 0) { std::env::set_var("SENTINELA_COLAB_STALL_S", n.to_string()); }
    // SG-202 P3: `--espera-s` fija la espera máxima por un slot del pool Colab (300 s por defecto).
    if let Some(n) = a.espera_s.filter(|n| *n > 0) { std::env::set_var("SENTINELA_COLAB_ESPERA_S", n.to_string()); }
    let en_colab = colab || colab_gpu;
    // SG-202 P2: `--solo-subir` deja el proyecto (y sus hermanas) en la sesión Colab sin ejecutar nada.
    if solo_subir {
        if !en_colab {
            eprintln!("sentinela run: --solo-subir solo vale con --colab (deja el proyecto subido en la sesión sin ejecutar nada)");
            return 2;
        }
        if !comando.is_empty() {
            eprintln!("sentinela run: --solo-subir no lleva comando; quita lo que va tras `--`");
            return 2;
        }
    }
    if comando.is_empty() && !solo_subir {
        eprintln!("sentinela: falta el comando; ejemplo: sentinela run -- npm run build");
        return 2;
    }
    // SG-221: `--traer remoto:local` baja archivos de la VM en el mismo viaje que el comando.
    let descargas = match sentinela_taller::overflow::descargas_de(en_colab, solo_subir, &a.traer) {
        Ok(d) => d,
        Err(msg) => { eprintln!("sentinela run: {msg}"); return 2; }
    };
    if !en_colab {
        if let Some(msg) = bloqueo_run(comando) {
            eprintln!("{msg}");
            return 75;
        }
        if let Some(msg) = bloqueo_script(comando, &a.proyecto, &a.area) {
            eprintln!("{msg}");
            return 75;
        }
        if let Some(msg) = bloqueo_builds_manual(comando, &a.proyecto, &a.area) { eprintln!("{msg}"); return 75; }
        if let Some(msg) = sentinela_base::guardia::bloqueo_en_run(comando) {
            eprintln!("{msg}");
            return 75;
        }
    }
    if en_colab {
        // SG-202 P2: `--solo-subir` no ejecuta comando; los bloqueos de comando no aplican.
        if !solo_subir {
            if let Some(msg) = bloqueos_colab(comando, a.salida.is_none(), &a.proyecto, &a.area, colab_gpu) {
                eprintln!("{msg}");
                return 75;
            }
            // SG-203: un script con `cargo` directo en --colab no se bloquea, pero se avisa.
            if let Some(aviso) = aviso_script_cargo_colab(comando, &a.proyecto, &a.area) { eprintln!("{aviso}"); }
        }
    }
    let ligero = !solo_subir && es_ligero(comando);
    if cfg!(target_os = "linux") && !solo_subir && ligero && a.salida.is_none() {
        let st = std::process::Command::new(&comando[0]).args(&comando[1..]).status();
        return st.map(|s| s.code().unwrap_or(1)).unwrap_or(2);
    }
    if cfg!(target_os = "linux") && !solo_subir && a.salida.is_none() {
        return sentinela_infra::heavy::ejecutar(comando, &sentinela_infra::heavy::Config::default());
    }
    let ctx = match contexto(&a.area) { Ok(c) => c, Err(c) => return c };
    let id = a.proyecto.clone().unwrap_or_else(proyecto_actual);
    if en_colab {
        let raiz = ctx.ficha(&id).map(|f| ctx.raiz(f))
            .unwrap_or_else(|_| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
        // SG-154: --colab empaqueta la réplica de la 66; sin asegurar ignores + flush se sube un árbol viejo.
        let mutagen = ctx.taller.mutagen.clone().unwrap_or_else(sentinela_taller::mutagen::binario);
        if let Err(e) = sentinela_taller::mutagen::asegurar(&mutagen, &id, &raiz, &ctx.taller.ignores_sync(&id), &ctx.ajustes) {
            eprintln!("sentinela: la réplica de {id} no se pudo sincronizar antes de --colab: {e}");
            return 2;
        }
        return sentinela_taller::overflow::colab::correr_run_en_colab(&ctx, &id, &raiz, comando, a.salida.as_deref().map(std::path::Path::new), colab_gpu, solo_subir, &descargas);
    }
    // La réplica al día antes de compilar: un `cargo` sobre un árbol viejo da errores que no existen.
    // SG-26: una lectura pura sobre `/var/tmp` no depende del árbol sincronizado.
    if !ligero {
        if let Err(e) = sentinela_taller::mutagen::flush(&sentinela_taller::mutagen::binario(), &id) {
            eprintln!("sentinela: la réplica de {id} no se pudo sincronizar: {e}");
        }
    }
    let dir = format!("{}/{id}", ctx.ajustes.dir_remoto.trim_end_matches('/'));
    let dir = dir.strip_prefix("~/").map_or_else(|| dir.clone(), |resto| format!("$HOME/{resto}"));
    let cita_dir = sentinela_base::cita::cita_remota(&dir)
        .unwrap_or_else(|_| sentinela_base::cita::cita(&dir));
    let linea = sentinela_base::cita::unir(comando);
    let timeout_env = std::env::var("CM_HEAVY_TIMEOUT_S").ok().and_then(|v| v.parse::<u64>().ok()).filter(|v| *v > 0);
    let orden = orden_run(&cita_dir, &linea, ligero, timeout_env);
    if let Some(ruta_out) = &a.salida {
        return correr_run_66_con_salida(&ctx, &orden, ruta_out, &id, comando, ligero);
    }
    let inicio = std::time::Instant::now();
    match sentinela_taller::transporte::correr_heredando(&ctx.ajustes, &orden) {
        Ok(c) => {
            if !ligero {
                let res = if c == 0 { "ok".to_owned() } else { format!("error:{c}") };
                sentinela_taller::uso::registrar_motor("66", &id, &format!("run {}", comando.join(" ")), &res, inicio.elapsed().as_secs(), 0, 0, 0.0);
            }
            c
        }
        Err(e) => { eprintln!("sentinela: {e}"); 2 }
    }
}

/// SG-115 (66): salida remota a fichero en streaming con resumen y registro en motores.
fn correr_run_66_con_salida(ctx: &Contexto, orden: &str, ruta_out: &str, id: &str, comando: &[String], ligero: bool) -> i32 {
    let ruta = std::path::Path::new(ruta_out);
    let mut cmd = std::process::Command::new(sentinela_base::ssh::cliente());
    cmd.args(["-o", "BatchMode=yes", "-o", "ConnectTimeout=10", "-o", "ServerAliveInterval=30", &ctx.ajustes.host, orden]);
    let inicio = std::time::Instant::now();
    let (codigo, stats) = match sentinela_taller::overflow::transmitir_a_fichero(cmd, ruta, false) {
        Ok((c, stats, _cola)) => (c, stats),
        Err(e) => { eprintln!("sentinela: {e}"); return 2; }
    };
    sentinela_taller::overflow::resumen_salida(ruta, &stats);
    if !ligero {
        let res = if codigo == 0 { "ok".to_owned() } else { format!("error:{codigo}") };
        let res = if stats.linea_max > 1_000_000 { format!("{res}:aviso-salida-grande:linea_max={}", stats.linea_max) } else { res };
        sentinela_taller::uso::registrar_motor("66", id, &format!("run {}", comando.join(" ")), &res, inicio.elapsed().as_secs(), 0, 0, 0.0);
    }
    codigo
}

/// `sentinela guardia on | off | estado | comprobar -- <cmd...> | modo <aviso|bloqueo> | hook-claude`.
/// Orden remota de `sentinela run` (SG-68 REV-09): sin `timeout` externo fijo; si
/// `CM_HEAVY_TIMEOUT_S` viene del entorno se pasa a `cm-heavy`, que aplica su propio techo.
fn orden_run(cita_dir: &str, linea: &str, ligero: bool, timeout_s: Option<u64>) -> String {
    let citada = sentinela_base::cita::cita(linea);
    if ligero { return format!("cd {cita_dir} && bash -lc {citada}"); }
    match timeout_s {
        Some(v) => format!("cd {cita_dir} && CM_HEAVY_TIMEOUT_S={v} cm-heavy bash -lc {citada}"),
        None => format!("cd {cita_dir} && cm-heavy bash -lc {citada}"),
    }
}

pub fn publicar_host(a: &PublicarArgs) -> i32 {
    let ctx = match contexto(&a.area) { Ok(c) => c, Err(c) => return c };
    // Escribir en DNS es de la usuaria (§3): sin `--aplicar` solo se enseña el plan.
    imprimir(ciclo::cloudflare::ejecutar(&ctx, &ciclo::cloudflare::Opciones {
        host: a.host.clone(), puerto: a.puerto, proyecto: a.proyecto.clone(),
        copiar_acceso: a.copiar_acceso.clone(), repuntar: a.repuntar, aplicar: a.aplicar,
    }))
}

#[cfg(test)]
mod pruebas {

    #[test]
    fn sg68_run_respeta_cm_heavy_timeout_s() {
        let con = super::orden_run("'~/taller/x'", "cargo test", false, Some(600));
        assert!(con.contains("CM_HEAVY_TIMEOUT_S=600 cm-heavy"), "{con}");
        assert!(!con.contains("timeout -k"), "sin timeout externo fijo: {con}");
        let sin = super::orden_run("'~/taller/x'", "cargo test", false, None);
        assert!(sin.contains("cm-heavy") && !sin.contains("CM_HEAVY_TIMEOUT_S"), "{sin}");
        let ligero = super::orden_run("'~/taller/x'", "ls", true, Some(600));
        assert!(!ligero.contains("cm-heavy"), "{ligero}");
    }
    use super::*;
    use crate::lectura::es_lectura_pura;
    use super::scripts::bloqueo_lectura_pura_colab;

    fn vecs(s: &[&str]) -> Vec<String> { s.iter().map(|x| (*x).to_owned()).collect() }

    #[test]
    fn ligero_solo_lecturas_y_typecheck_real() {
        assert!(es_ligero(&vecs(&["tail", "-1", "/var/tmp/a.log"])));
        assert!(es_ligero(&vecs(&["grep", "-n", "x", "archivo"])));
        assert!(es_ligero(&vecs(&["npm", "--prefix", "interfaz", "run", "typecheck"])));
        assert!(!es_ligero(&vecs(&["cargo", "build", "--bin", "splint"])));
        assert!(!es_ligero(&vecs(&["grep", "x", "archivo", ">", "salida"])));
    }

    #[test]
    fn bash_c_es_ligero_solo_con_lecturas_puras() {
        assert!(es_ligero(&vecs(&["bash", "-c", "grep -n x | tail -12"])));
        assert!(es_ligero(&vecs(&["bash", "-c", "test -f /var/tmp/x && echo ok"])));
        assert!(es_ligero(&vecs(&["bash", "-lc", "tail -5 log"])));
        assert!(es_ligero(&vecs(&["bash", "-c", "md5sum /var/tmp/x 2>/dev/null; tail -3 /var/tmp/f.log"])));
        assert!(es_ligero(&vecs(&["bash", "-c", "grep -n x f 2>&1 | tail -5"])));
        assert!(es_ligero(&vecs(&["bash", "-c", "echo hola > /dev/null; echo ok"])));
        assert!(es_ligero(&vecs(&["bash", "-c", "md5sum /etc/hostname 2> /dev/null"])));
        assert!(!es_ligero(&vecs(&["bash", "-c", "tail a >> b"])));
        for malo in [
            ["bash", "-c", "while true; do sleep 1; tail a; done"],
            ["bash", "-c", "sleep 290; tail -3 a"],
            ["bash", "-c", "tail a > b"],
            ["bash", "-c", "tail a | tee b"],
            ["bash", "-c", "date; tmux ls; ps aux"],
            ["bash", "-c", "echo $(cat a)"],
        ] {
            assert!(!es_ligero(&vecs(&malo)), "debió ser pesado: {malo:?}");
        }
    }

    #[test]
    fn check_en_taller_anidado_es_ligero_y_la_lectura_pura_se_detecta() {
        assert!(es_ligero(&vecs(&["bash", "-lc", "cd /home/dev/taller/granulador-vst && ~/.local/bin/sentinela check --en-taller interfaz/src/ModalEnvolvente.tsx"])));
        assert!(!es_ligero(&vecs(&["bash", "-lc", "cd /home/dev/taller/x && cargo test filtro"])));
        assert!(es_lectura_pura(&vecs(&["bash", "-c", "ls ref/ckh6e | head -8; echo RC=$?"])));
        assert!(!es_lectura_pura(&vecs(&["bash", "ref/ckh6e/sh/rd-i2-3-verify.sh"])));
        assert!(!es_lectura_pura(&vecs(&["npm", "run", "typecheck"])));
        assert!(es_lectura_pura(&vecs(&["python3", "-c", "import os; print(os.listdir('.'))"])));
        assert!(!es_lectura_pura(&vecs(&["python3", "-c", "print('OK')"])));
        assert!(!es_lectura_pura(&vecs(&["python3", "-c", "open('x','w').write('a')"])));
    }

    #[test]
    fn sg64_lecturas_de_sistema_y_consultas_son_ligeras() {
        assert!(es_ligero(&vecs(&["bash", "-c", "ldd --version | head -1; nproc"])));
        assert!(es_ligero(&vecs(&["bash", "-c", "tmux ls"])));
        assert!(es_ligero(&vecs(&["tmux", "has-session", "-t", "x"])));
        assert!(!es_ligero(&vecs(&["tmux", "new-session", "-d", "-s", "x"])));
        assert!(es_ligero(&vecs(&["sentinela", "--version"])));
        assert!(es_ligero(&vecs(&["bash", "-c", "sentinela reglas 2>/dev/null | head -3"])));
        assert!(!es_ligero(&vecs(&["bash", "-c", "uname -a > /tmp/x"])));
    }

    #[test]
    fn sg92_sed_sin_inplace_y_cut_son_lectura() {
        assert!(es_ligero(&vecs(&["sed", "-n", "35,75p", "archivo.log"])));
        // SG-98: sed con w (escribe fichero) o -f (script externo) ya no es lectura.
        assert!(!es_ligero(&vecs(&["sed", "-n", "1w /tmp/x", "archivo.log"])));
        assert!(!es_ligero(&vecs(&["sed", "-f", "script.sed", "archivo.log"])));
        assert!(es_ligero(&vecs(&["bash", "-c", "ps aux | grep x | cut -c1-40 | head -8"])));
        assert!(es_lectura_pura(&vecs(&["cut", "-d:", "-f2", "/etc/passwd"])));
        assert!(!es_ligero(&vecs(&["sed", "-i", "s/a/b/", "archivo"])));
        assert!(!es_ligero(&vecs(&["bash", "-c", "sed -i s/a/b/ archivo"])));
        assert!(!es_ligero(&vecs(&["sed", "--in-place", "s/a/b/", "archivo"])));
        assert!(!es_ligero(&vecs(&["sed", "-ni", "s/a/b/", "archivo"])));
    }

    #[test]
    fn bloquea_polling_y_daemons_en_run() {
        assert!(bloqueo_run(&vecs(&["bash", "-c", "while true; do sleep 60; tail a; done"])).is_some());
        assert!(bloqueo_run(&vecs(&["nohup", "mi-bin", "&"])).is_some());
        assert!(bloqueo_run(&vecs(&["cargo", "build", "--release"])).is_none());
    }

    #[test]
    fn sg170_lectura_pura_colab_y_gpu() {
        let c = |v: &[&str]| vecs(v);
        let py = c(&["python3", "-c", "import os; print(os.listdir('.'))"]);
        assert!(bloqueo_lectura_pura_colab(&py, "python3 -c import os", false).is_some());
        let ls_content = c(&["bash", "-c", "ls /content"]);
        assert!(bloqueo_lectura_pura_colab(&ls_content, "bash -c ls /content", false).is_none());
        assert!(bloqueo_lectura_pura_colab(&ls_content, "bash -c ls /content", true).is_some());
        let ok = c(&["python3", "-c", "print('OK')"]);
        assert!(bloqueo_lectura_pura_colab(&ok, "python3 -c print('OK')", true).is_none());
    }

    #[test]
    fn sg154_run_colab_sincroniza_mutagen() {
        let fuente = include_str!("mando.rs");
        let bloque = fuente.split("if en_colab {").find(|b| b.contains("correr_run_en_colab")).unwrap_or("");
        assert!(bloque.contains("mutagen::asegurar"), "run --colab debe asegurar la réplica antes de empaquetar");
        assert!(bloque.contains("ignores_sync(&id)"), "run --colab debe aplicar los ignores vigentes");
    }

    #[test]
    fn sg202_solo_subir_exige_colab_y_rechaza_comando() {
        assert_eq!(super::run(&super::RunArgs { solo_subir: true, ..Default::default() }), 2);
        assert_eq!(super::run(&super::RunArgs { comando: vecs(&["ls"]), colab: true, solo_subir: true, ..Default::default() }), 2);
    }

    #[test]
    fn los_prefijos_no_esquivan_el_bloqueo_en_run() {
        let c = |v: &[&str]| sentinela_base::guardia::bloqueo_en_run(&vecs(v));
        assert!(c(&["bash", "-c", "timeout 5 sleep 5"]).is_some());
        assert!(c(&["bash", "-c", "nice -n 5 cargo test"]).is_some());
        assert!(c(&["env", "X=1", "ssh", "dev66", "ls"]).is_some());
        assert!(c(&["timeout", "5", "tail", "-5", "/tmp/x"]).is_none());
        assert!(c(&["env", "X=1", "grep", "-n", "x", "archivo"]).is_none());
    }

    /// SG-221: `--traer` exige `--colab` y no va con `--solo-subir`.
    #[test]
    fn sg221_traer_exige_colab() {
        assert_eq!(super::run(&super::RunArgs { comando: vecs(&["true"]), traer: vec!["/content/a:/tmp/a".into()], ..Default::default() }), 2);
        assert_eq!(super::run(&super::RunArgs { colab: true, solo_subir: true, traer: vec!["/content/a:/tmp/a".into()], ..Default::default() }), 2);
    }
}
