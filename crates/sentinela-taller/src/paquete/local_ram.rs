//! Pista local en RAM de 'sentinela cargo' (SG-22/L2): compila en el portatil dentro de la
//! sesion 'ram up' si todo aplica; si no, devuelve None y la cascada normal sigue intacta.

use crate::contexto::Contexto;

use super::cargo::{Opciones, Plan};

/// L2: compila en el portatil dentro de la sesion RAM si todo aplica; None = via taller.
/// Aplica con --local-ram (opt-in) o [local_ram] activo; exige Windows, sesion montada, RAM
/// libre sobre la guarda, subcomando apto y proyecto sin BD (esos van siempre al taller).
pub(super) fn correr_local_si_aplica(ctx: &Contexto, op: &Opciones, plan: &Plan) -> Option<i32> {
    if !cfg!(windows) || !(op.local_ram || ctx.taller.local_ram.activo) { return None; }
    let sub = plan.args.first().map(String::as_str).unwrap_or("");
    if !matches!(sub, "check" | "clippy" | "build" | "test") { return None; }
    // BD explicita en config -> al taller (alli vive la base); el nombre derivado del paquete no excluye.
    let con_bd = ctx.taller.proyectos.get(&plan.id).and_then(|p| p.basedatos.as_ref()).is_some();
    if con_bd { return None; }
    // Suite sin filtro: en la 66 (el candado SG-12 manda y el target completo no cabe en 3 GB).
    if sub == "test" && !super::cargo::tiene_filtro(&plan.args[1..]) { return None; }
    let cfg = &ctx.taller.local_ram;
    if !crate::ram::sesion_activa(cfg) {
        if op.local_ram { eprintln!("sentinela cargo: --local-ram sin sesion RAM (sentinela ram up); via taller"); }
        return None;
    }
    if let Some(libre) = crate::ram::ram_libre_gb() {
        if libre < cfg.min_libre_gb as f64 {
            if op.local_ram { eprintln!("sentinela cargo: RAM libre {libre:.2} GB bajo la guarda; via taller"); }
            return None;
        }
    }
    correr_local(cfg, plan)
}

/// Lanza cargo en el arbol local con el entorno de la sesion (target/TEMP en la RAM, jobs = hilos).
/// Quita RUSTC_WRAPPER: sccache no esta en el portatil (ver L0) y con el ausente cargo falla antes de empezar.
fn correr_local(cfg: &crate::taller::LocalRamCfg, plan: &Plan) -> Option<i32> {
    let mut cmd = std::process::Command::new("cargo");
    cmd.current_dir(&plan.raiz).args(&plan.args).env_remove("RUSTC_WRAPPER");
    for (k, v) in crate::ram::entorno_para(cfg, &plan.id) { cmd.env(k, v); }
    for par in &plan.env {
        if let Some((k, v)) = par.split_once('=') { cmd.env(k, v); }
    }
    let mut rutas: Vec<String> = plan.prepath.clone();
    if let Some(casa) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
        let bin = std::path::PathBuf::from(casa).join(".cargo").join("bin");
        rutas.push(bin.to_string_lossy().into_owned());
    }
    let previa = std::env::var("PATH").unwrap_or_default();
    let mut path = rutas.join(";");
    if !path.is_empty() && !previa.is_empty() { path.push(';'); }
    path.push_str(&previa);
    cmd.env("PATH", path);
    match cmd.status() {
        Ok(s) => Some(s.code().unwrap_or(1)),
        Err(e) => {
            eprintln!("sentinela cargo: local-ram no pudo lanzar cargo ({e}); via taller");
            None
        }
    }
}
