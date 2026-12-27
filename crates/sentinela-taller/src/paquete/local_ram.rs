//! Pista local en RAM de 'sentinela cargo' (SG-22/L2): compila en el portatil dentro de la
//! sesion 'ram up' si todo aplica; si no, devuelve None y la cascada normal sigue intacta.

use crate::contexto::Contexto;

use super::cargo::{Opciones, Plan};

/// L2: compila en el portatil dentro de la sesion RAM si todo aplica; None = via taller.
/// Aplica con --local-ram (opt-in) o [local_ram] activo; exige Windows, sesion montada, RAM
/// libre sobre la guarda, subcomando apto y proyecto sin BD (esos van siempre al taller).
pub(super) fn correr_local_si_aplica(ctx: &Contexto, op: &Opciones, plan: &Plan, libre: Option<f64>) -> Option<i32> {
    if !cfg!(windows) { return None; }
    // `fmt` es rustfmt puro: no usa R:, ni target, ni los 4 GB de guarda de RAM. Si el portátil
    // lo tiene, corre aquí antes de cualquier guarda (SG-55); sin rustfmt local, al taller.
    if plan.args.first().map(String::as_str) == Some("fmt") && fmt_local_disponible() {
        let mut cmd = std::process::Command::new(ruta_cargo_local());
        cmd.current_dir(&plan.raiz).args(&plan.args).env_remove("RUSTC_WRAPPER");
        return cmd.status().ok().map(|s| s.code().unwrap_or(1));
    }
    if !(op.local_ram || ctx.taller.local_ram.activo) { return None; }
    let sub = plan.args.first().map(String::as_str).unwrap_or("");
    if !matches!(sub, "check" | "clippy" | "build" | "test" | "fmt") { return None; }
    if sub == "fmt" && !fmt_local_disponible() { return None; }
    if sub == "clippy" && !clippy_local_disponible() { return None; }
    // --release, --profile release* y --ignored van al pool remoto (colab-1 8 vCPU) salvo que pidan --local-ram.
    let overflow_listo = ctx.taller.overflow.activo && !ctx.taller.overflow.trabajadores.is_empty();
    if !op.local_ram && overflow_listo && cede_a_pool(&plan.args) { return None; }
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
    // L6: con la sesion ya montada basta la guarda diferenciada (4 GB); aviso en 1 linea al caer.
    let libre = libre.or_else(crate::ram::ram_libre_gb);
    let guarda = crate::ram::guarda_con_sesion(cfg);
    if let Some(l) = libre {
        if l < guarda {
            eprintln!("sentinela cargo: RAM libre {l:.2} GB < guarda {guarda:.1} GB con sesion montada; via taller");
            return None;
        }
    }
    // L6: un solo build local a la vez (con 8 hilos x 2 agentes la RAM no da).
    let Some(_cerrojo) = CerrojoLocal::tomar() else {
        eprintln!("sentinela cargo: un build local ya esta en curso; via taller");
        return None;
    };
    if !crate::ram::asegurar_espacio(cfg, &plan.id) {
        let libre_r = crate::ram::espacio_libre_gb(&cfg.letra)
            .map(|g| format!("{g:.2} GB"))
            .unwrap_or_else(|| "?".to_owned());
        eprintln!("sentinela cargo: {} con {libre_r} libres (< minimo {:.1} GB) tras podar target viejos; via taller", cfg.letra, crate::ram::MIN_ESPACIO_R_GB);
        return None;
    }
    // SG-187 F2: cuota y guard de disco también en la vía local de `sentinela cargo`.
    let target = crate::ram::entorno_para_con(cfg, &plan.id, libre, None)
        .into_iter()
        .find_map(|(k, v)| (k == "CARGO_TARGET_DIR").then_some(v))
        .unwrap_or_default();
    let mut tokens = vec![format!("CARGO_TARGET_DIR={target}"), "cargo".to_owned()];
    tokens.extend(plan.args.clone());
    if let Some(b) = sentinela_base::guardia::evaluar_pesado_local(&tokens, Some(&plan.raiz)) {
        eprintln!("guardia: {}. Usa: {}", b.motivo, b.sugerencia);
        return Some(75);
    }
    correr_local(cfg, plan, libre)
}

/// Lanza cargo en el arbol local con el entorno de la sesion (target/TEMP en la RAM, jobs = hilos).
/// Quita RUSTC_WRAPPER: sccache no esta en el portatil (ver L0) y con el ausente cargo falla antes de empezar.
fn correr_local(cfg: &crate::taller::LocalRamCfg, plan: &Plan, libre: Option<f64>) -> Option<i32> {
    let mut cmd = std::process::Command::new(ruta_cargo_local());
    cmd.current_dir(&plan.raiz).args(&plan.args).env_remove("RUSTC_WRAPPER");
    // L6: lld-link del toolchain si existe y el usuario no fijo ya otro linker MSVC.
    let lld = (std::env::var_os("CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER").is_none())
        .then(crate::ram::lld_link).flatten();
    let jobs = crate::ram::jobs_para(libre);
    let ram_txt = libre.map(|g| format!("{g:.1} GB libres")).unwrap_or_else(|| "? GB".to_owned());
    let linker = if lld.is_some() { "lld-link" } else { "msvc" };
    eprintln!("[sentinela -> {} local | {} | jobs={} | {linker}]", cfg.letra, ram_txt, jobs);
    for (k, v) in crate::ram::entorno_para_con(cfg, &plan.id, libre, lld.as_deref()) { cmd.env(k, v); }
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
    let inicio = std::time::Instant::now();
    match cmd.status() {
        Ok(s) => {
            let codigo = s.code().unwrap_or(1);
            let res = if codigo == 0 { "ok".to_owned() } else { format!("error:{codigo}") };
            crate::uso::registrar_motor(&cfg.letra, &plan.id, &plan.args.join(" "), &res, inicio.elapsed().as_secs(), 0, 0, 0.0);
            Some(codigo)
        }
        Err(e) => {
            eprintln!("sentinela cargo: local-ram no pudo lanzar cargo ({e}); via taller");
            None
        }
    }
}

/// Ruta de cargo en el portatil: `$CARGO`, luego `~/.cargo/bin/cargo.exe` si existe,
/// luego `cargo` del PATH. Sin esto, con el PATH sin `~/.cargo/bin` el spawn falla y
/// la pista local (fmt incluido) caia en silencio a la 66 (SG-55).
fn ruta_cargo_local() -> std::path::PathBuf {
    let candidato = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(|casa| {
            let base = std::path::PathBuf::from(casa).canonicalize().unwrap_or_else(|_| std::path::PathBuf::from("."));
            base.join(".cargo").join("bin").join("cargo.exe")
        })
        .filter(|p| p.is_file());
    elegir_cargo(std::env::var_os("CARGO"), candidato)
}

fn elegir_cargo(cargo_env: Option<std::ffi::OsString>, candidato: Option<std::path::PathBuf>) -> std::path::PathBuf {
    if let Some(c) = cargo_env {
        if !c.is_empty() { return std::path::PathBuf::from(c); }
    }
    candidato.unwrap_or_else(|| std::path::PathBuf::from("cargo"))
}

#[test]
fn cargo_local_usa_env_o_candidato_o_path() {
    assert_eq!(elegir_cargo(None, None), std::path::PathBuf::from("cargo"));
    let cand = std::path::PathBuf::from("C:/x/cargo.exe");
    assert_eq!(elegir_cargo(Some(std::ffi::OsString::from("C:/y/cargo.exe")), Some(cand.clone())), std::path::PathBuf::from("C:/y/cargo.exe"));
    assert_eq!(elegir_cargo(Some(std::ffi::OsString::new()), Some(cand.clone())), cand);
}

fn fmt_local_disponible() -> bool {
    let Some(casa) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) else { return false };
    let toolchains = std::path::PathBuf::from(casa).join(".rustup").join("toolchains");
    let Ok(leidas) = std::fs::read_dir(toolchains) else { return false };
    leidas.flatten().any(|e| { let bin = e.path().join("bin"); bin.join("rustfmt.exe").is_file() || bin.join("rustfmt").is_file() })
}

fn clippy_local_disponible() -> bool {
    let Some(casa) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) else { return false };
    let toolchains = std::path::PathBuf::from(casa).join(".rustup").join("toolchains");
    let Ok(leidas) = std::fs::read_dir(toolchains) else { return false };
    leidas.flatten().any(|e| e.path().join("bin").join("cargo-clippy.exe").is_file())
}

fn cede_a_pool(args: &[String]) -> bool {
    let es_release = args.first().map(String::as_str) == Some("build")
        && crate::overflow::es_perfil_release(args);
    let es_ignored = args.iter().any(|a| a == "--ignored" || a == "--include-ignored");
    es_release || es_ignored
}

/* L6: cerrojo exclusivo de un slot para el build local (mismo patron que el overflow). */
struct CerrojoLocal { _archivo: std::fs::File }

impl CerrojoLocal {
    fn tomar() -> Option<Self> {
        let ruta = crate::config::ruta_config().parent().map(|d| d.join("local-ram.lock"))?;
        Self::tomar_en(&ruta)
    }

    fn tomar_en(ruta: &std::path::Path) -> Option<Self> {
        if let Some(dir) = ruta.parent() { std::fs::create_dir_all(dir).ok()?; }
        let archivo = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(ruta).ok()?;
        archivo.try_lock().ok()?;
        Some(Self { _archivo: archivo })
    }
}

#[cfg(test)]
mod pruebas {
    use super::CerrojoLocal;

    #[test]
    fn un_solo_slot_local() {
        let ruta = std::env::temp_dir().join(format!("sentinela-local-ram-{}.lock", std::process::id()));
        let _ = std::fs::remove_file(&ruta);
        let a = CerrojoLocal::tomar_en(&ruta);
        assert!(a.is_some(), "el primer slot debe tomarse");
        assert!(CerrojoLocal::tomar_en(&ruta).is_none(), "el segundo a la vez no");
        drop(a);
        assert!(CerrojoLocal::tomar_en(&ruta).is_some(), "liberado el slot, vuelve a tomarse");
        let _ = std::fs::remove_file(&ruta);
    }

    #[test]
    fn cede_release_e_ignored_al_pool() {
        assert!(super::cede_a_pool(&["build".into(), "--release".into()]));
        assert!(super::cede_a_pool(&["build".into(), "--profile".into(), "release-rapido".into()]));
        assert!(super::cede_a_pool(&["test".into(), "algo".into(), "--".into(), "--ignored".into()]));
        assert!(!super::cede_a_pool(&["check".into(), "--workspace".into()]));
    }
}
