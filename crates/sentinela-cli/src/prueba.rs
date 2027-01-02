/*! `sentinela test [filtro]`: compila y prueba en el taller solo las etapas que el alcance pide.

[por que el plan se calcula en el taller] El sello verde y el `cm-heavy` viven allí: quien corre las
etapas es quien sabe qué ya está medido. El portátil solo calcula la huella (necesita `.git`) y
manda el manifiesto; este comando corre en el taller con `--en-taller` y no crea nada propio.

[por que no hay `cargo` invocado por fuera de `cm-heavy`] AGENTS §2: el lock, el target y
`RUSTC_WRAPPER=` son del wrapper. Aquí se compone exactamente esa línea (`rcargo` la genera igual)
porque el binario ya está en el taller y no puede volver a pasar por Node. */

use std::path::{Path, PathBuf};

use sentinela_alcance::cache;
use sentinela_alcance::nivel::{Etapa, Nivel};
use sentinela_base::cita::cita;
use sentinela_alcance::plan::{self, Plan};
use sentinela_alcance::Manifiesto;

pub struct Opciones {
    /// Manifiesto del portátil; sin él se usa la huella del árbol entero y el nivel completo.
    pub alcance: Option<PathBuf>,
    pub raiz: PathBuf,
    pub proyecto: Option<String>,
    /// Filtro de `cargo test`.
    pub filtro: Option<String>,
    /// Confirma la suite completa sobre un alcance que no la pide (SG-12).
    pub completa: bool,
    /// Motivo registrado de esa confirmación.
    pub motivo: Option<String>,
    /// Host SSH del taller (`dev66`).
    pub host: String,
    /// Réplica del proyecto en el taller (`/home/dev/taller/<id>`).
    pub dir_remoto: String,
    /// `CARGO_TARGET_DIR` del proyecto en el taller.
    pub target: String,
    /// Raíz de los targets del taller (`/var/tmp/glory-target`): con la rama real del manifiesto
    /// se arma aquí el mismo target que calcula el taller.
    pub target_base: String,
    /// Envoltorio de carga pesada (`cm-heavy`).
    pub lock: String,
    /// Ejecutarse aquí mismo: es el taller, ya con la réplica delante.
    pub en_taller: bool,
}

pub fn ejecutar(opciones: &Opciones) -> i32 {
    if opciones.en_taller { return local(opciones); }
    // Sin manifiesto y desde un repo del portátil: se calcula aquí y se delega, igual que `check`.
    // Antes fallaba pidiendo `--alcance`, un paso que el agente se olvidaba.
    if opciones.alcance.is_none() && !crate::check::en_replica(&opciones.raiz) {
        if let Some(raiz) = crate::check::raiz_git(&opciones.raiz) {
            return auto_alcance(opciones, &raiz);
        }
    }
    delegar(opciones)
}

/// Alcance + delegación en un paso desde el repo del portátil (mismo contrato que `check`).
fn auto_alcance(opciones: &Opciones, raiz: &Path) -> i32 {
    let version = env!("CARGO_PKG_VERSION");
    let proyecto = raiz.canonicalize().ok()
        .and_then(|r| r.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "proyecto".to_owned());
    // `--completa` fuerza el nivel completo aunque el clasificador vea un cambio pequeño.
    let mut plan = match plan::calcular(raiz, &proyecto, version, opciones.completa, None) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("sentinela: {e}");
            return 2;
        }
    };
    // SG-3/A1.4: si el arbol esta en docs (p. ej. tras commitear roadmap) pero hay un sello
    // parcial o incompleto para esta huella de codigo, se corre el nivel que falta en vez de salir.
    if plan.sin_etapas() {
        let pendiente_codigo = cache::leer(&proyecto, &plan.huella.valor)
            .filter(|s| s.nivel != Nivel::Docs && !s.basta_para(s.nivel, &plan.stack, version))
            .map(|s| s.nivel)
            .or_else(|| opciones.completa.then_some(Nivel::Completo));
        if let Some(nivel_faltante) = pendiente_codigo {
            if let Ok(p2) = plan::calcular(raiz, &proyecto, version, false, Some(nivel_faltante)) {
                plan = p2;
            }
        }
    }
    if plan.sin_etapas() {
        if let Some(aviso) = aviso_completa_docs(&plan, None, opciones.completa) { eprintln!("sentinela: {aviso}"); }
        println!("{}", plan.resumen());
        return 0;
    }
    if plan.pruebas_pendientes().is_empty() { return sin_pruebas(&plan, &[]); }
    if plan.nivel == Nivel::Completo && !acotado(opciones) {
        let sugerencia = sentinela_alcance::clasificador::filtro_de_modulo(&plan.huella.rutas).map(|f| format!("sentinela test {f}")).unwrap_or_else(|| "sentinela test <filtro>".to_owned());
        if let Err(codigo) = sentinela_base::uso::comprobar(&proyecto, plan.huella.corta(), plan.nivel, Nivel::Completo, opciones.completa, opciones.motivo.as_deref(), &sugerencia) { return codigo; }
    }
    let manifiesto = Manifiesto {
        huella: plan.huella.valor.clone(),
        commit: plan.huella.commit.clone(),
        rama: plan.huella.rama.clone(),
        proyecto: proyecto.clone(),
        nivel: plan.nivel,
        version: version.to_owned(),
        rutas: plan.huella.rutas.clone(),
        lineas_nuevas: Default::default(),
    };
    let ruta = crate::check::manifiesto_local(&proyecto);
    if let Err(e) = manifiesto.escribir(&ruta) {
        eprintln!("sentinela: {e}");
        return 2;
    }
    let mut delegadas = Opciones {
        alcance: Some(ruta), raiz: raiz.to_path_buf(), proyecto: Some(proyecto), filtro: opciones.filtro.clone(), completa: opciones.completa, motivo: opciones.motivo.clone(),
        host: opciones.host.clone(), dir_remoto: opciones.dir_remoto.clone(),
        target: opciones.target.clone(), target_base: opciones.target_base.clone(),
        lock: opciones.lock.clone(), en_taller: false,
    };
    // La rama del manifiesto decide el target del taller; se recalcula con ella (el padre de
    // `target` es el `target_base` de la config, que `preparar_prueba` ya resolvió).
    delegadas.target = format!(
        "{}/{}_{}",
        delegadas.target_base.trim_end_matches('/'),
        delegadas.proyecto.clone().unwrap_or_default(),
        sentinela_taller::rutas::slug_rama(&manifiesto.rama),
    );
    // `dir_remoto` en Opciones ya es la carpeta del proyecto: se reconstruye el target con la raíz base.
    delegar_con(&delegadas, &manifiesto, false)
}

/// `delegar` con un manifiesto ya calculado (evita leerlo del disco otra vez).
fn delegar_desde(opciones: &Opciones, manifiesto: &Manifiesto) -> i32 {
    delegar_con(opciones, manifiesto, true)
}

fn delegar_con(opciones: &Opciones, manifiesto: &Manifiesto, comprobar_uso: bool) -> i32 {
    let version = env!("CARGO_PKG_VERSION");
    let proyecto = opciones.proyecto.clone().unwrap_or_else(|| manifiesto.proyecto.clone());
    let plan = plan::desde_manifiesto(manifiesto, &opciones.raiz, version);
    if comprobar_uso && !acotado(opciones) && manifiesto.nivel == Nivel::Completo {
        let real = sentinela_alcance::clasificador::clasificar(&manifiesto.rutas, &sentinela_alcance::stack::Stack::detectar(&opciones.raiz), false);
        let sugerencia = sentinela_alcance::clasificador::filtro_de_modulo(&manifiesto.rutas).map(|f| format!("sentinela test {f}")).unwrap_or_else(|| "sentinela test <filtro>".to_owned());
        let corta: String = manifiesto.huella.chars().take(12).collect();
        if let Err(codigo) = sentinela_base::uso::comprobar(&manifiesto.proyecto, &corta, real, Nivel::Completo, opciones.completa, opciones.motivo.as_deref(), &sugerencia) { return codigo; }
    }
    if plan.sin_etapas() {
        if let Some(aviso) = aviso_completa_docs(&plan, opciones.alcance.as_deref(), opciones.completa) { eprintln!("sentinela: {aviso}"); }
        println!("{}", plan.resumen());
        return 0;
    }
    let pendientes = pendientes_de(&plan, opciones);
    if pendientes.is_empty() { return sin_pruebas(&plan, &pendientes); }
    // `dir_remoto` ya es la carpeta del proyecto en la réplica (lo resuelve `preparar_prueba`).
    let remoto = opciones.dir_remoto.trim_end_matches('/').to_owned();
    let destino = crate::remoto::ruta_remota(&proyecto);
    let filtro = opciones.filtro.as_ref().map(|f| format!(" {}", cita(f))).unwrap_or_default();
    let extra = if opciones.completa { let m = opciones.motivo.as_ref().map(|x| format!(" --motivo {}", cita(x))).unwrap_or_default(); format!(" --completa{m}") } else { String::new() };
    let sub = format!(
        "test --en-taller --alcance {destino} --raiz {} --proyecto {}{filtro}{extra}",
        cita(&remoto), cita(&proyecto),
    );
    let orden = crate::remoto::orden_con_manifiesto(&destino, &sub);
    let inicio = std::time::Instant::now();
    let codigo = crate::remoto::delegar_manifiesto(&opciones.host, &orden, manifiesto);
    let res = if codigo == 0 { "ok".to_owned() } else { format!("error:{codigo}") };
    let cmd_txt = format!("test{}", opciones.filtro.as_ref().map(|f| format!(" {f}")).unwrap_or_default());
    sentinela_taller::uso::registrar_motor("66", &proyecto, &cmd_txt, &res, inicio.elapsed().as_secs(), 0, 0, 0.0);
    if codigo == 0 {
        if let Err(e) = cache::anotar(
            &proyecto, &manifiesto.huella, &manifiesto.commit, &manifiesto.rama,
            manifiesto.nivel, &pendientes, version,
        ) {
            eprintln!("sentinela: sello no guardado: {e}");
        }
    }
    codigo
}

/// Ejecuta las etapas que falten, aquí. Devuelve el código de salida del gate.
fn local(opciones: &Opciones) -> i32 {
    if cfg!(windows) {
        let mut tokens = vec!["cargo".to_owned(), "test".to_owned()];
        if let Some(f) = &opciones.filtro { tokens.push(f.clone()); }
        if let Some(b) = sentinela_base::guardia::evaluar_pesado_local(&tokens, Some(&opciones.raiz)) {
            eprintln!("guardia: {}. Usa: {}", b.motivo, b.sugerencia);
            return 75;
        }
    }
    let version = env!("CARGO_PKG_VERSION");
    let plan = match calcular(opciones, version) {
        Ok(plan) => plan,
        Err(e) => {
            eprintln!("sentinela: {e}");
            return 2;
        }
    };
    if plan.sin_etapas() {
        if let Some(aviso) = aviso_completa_docs(&plan, opciones.alcance.as_deref(), opciones.completa) { eprintln!("sentinela: {aviso}"); }
        println!("{}", plan.resumen());
        return 0;
    }
    let pendientes = pendientes_de(&plan, opciones);
    if pendientes.is_empty() { return sin_pruebas(&plan, &pendientes); }
    if plan.nivel == Nivel::Completo && !acotado(opciones) {
        let real = sentinela_alcance::clasificador::clasificar(&plan.huella.rutas, &sentinela_alcance::stack::Stack::detectar(&opciones.raiz), false);
        let sugerencia = sentinela_alcance::clasificador::filtro_de_modulo(&plan.huella.rutas).map(|f| format!("sentinela test {f}")).unwrap_or_else(|| "sentinela test <filtro>".to_owned());
        let proyecto_local = opciones.proyecto.clone().unwrap_or_else(|| "proyecto".to_owned());
        if let Err(codigo) = sentinela_base::uso::comprobar(&proyecto_local, plan.huella.corta(), real, Nivel::Completo, opciones.completa, opciones.motivo.as_deref(), &sugerencia) { return codigo; }
    }
    // SG-8: si la ficha declara comandos.gate, manda ese comando (target/features del proyecto)
    // en vez de las etapas fijas, que en Tauri/VST no compilan en Linux.
    if opciones.filtro.is_none() {
        if let Some(gate) = gate_de(opciones) {
            return correr_gate(opciones, &plan, &pendientes, &gate, version);
        }
    } else if opciones.completa {
        eprintln!("sentinela: con --completa manda la suite completa; el filtro no se aplica");
    }
    println!("{}", plan.resumen_pruebas_de(&pendientes));

    // Se firma etapa por etapa: si la tercera falla, las dos primeras quedan verdes y no se repiten.
    for etapa in pendientes {
        let inicio = std::time::Instant::now();
        if let Err(codigo) = correr(opciones, &plan, etapa) { return codigo; }
        if let Some(aviso) = aviso_lento(etapa, inicio.elapsed()) { eprintln!("sentinela: {aviso}"); }
        if let Err(e) = firmar(opciones, &plan, &[etapa], version) {
            eprintln!("sentinela: sello no guardado: {e}");
        }
    }
    0
}

/// Lleva el manifiesto al taller y corre allí el mismo binario en modo `--en-taller`.
///
/// [por que por stdin y no por `scp`] Un `scp` es un segundo camino a la misma máquina; con la
/// entrada estándar el manifiesto viaja en la misma conexión que la orden y no queda un archivo
/// suelto que limpiar. `BatchMode=yes` impide que ssh se quede pidiendo contraseña.
fn delegar(opciones: &Opciones) -> i32 {
    let manifiesto = match &opciones.alcance {
        Some(ruta) => match Manifiesto::leer(ruta) {
            Ok(m) => m,
            Err(e) => {
                eprintln!("sentinela: {e}");
                return 2;
            }
        },
        None => {
            eprintln!("sentinela: `test` fuera del taller necesita `--alcance` (lo escribe `sentinela alcance`)");
            return 2;
        }
    };
    delegar_desde(opciones, &manifiesto)
}

/// Aviso cuando una etapa de pruebas pasa de 30 s: el presupuesto del taller es 60 s.
///
/// [por que solo pruebas] `cargo check` de un crate grande puede pasar de 30 s sin ser un problema;
/// una prueba lenta sí devora el presupuesto y esconde un test mal escrito o un `opt-level` bajo.
fn aviso_lento(etapa: Etapa, duracion: std::time::Duration) -> Option<String> {
    if duracion <= std::time::Duration::from_secs(30) { return None; }
    if !matches!(etapa, Etapa::TestsCrate | Etapa::SuiteCompleta) { return None; }
    Some(format!(
        "{} tardó {} s (> 30 s): marca los tests lentos con `#[ignore]` o usa `[profile.test] opt-level = 2`",
        etapa.etiqueta(), duracion.as_secs(),
    ))
}

/// V158 (2): `--completa` sobre un alcance que es solo documentación no tiene etapas que correr;
/// el aviso nombra el manifiesto y remite a `check --all` en vez de devolver un verde mudo.
fn aviso_completa_docs(plan: &Plan, alcance: Option<&Path>, completa: bool) -> Option<String> {
    if !completa || plan.nivel != Nivel::Docs || !plan.sin_etapas() { return None; }
    let origen = alcance.map(|r| format!(" (manifiesto {})", r.display())).unwrap_or_default();
    Some(format!("aviso: `test --completa` con alcance solo-documentación{origen}: no hay etapas de prueba que correr; para validar la documentación usa `sentinela check --all`"))
}

/// Filtro sin `--completa`: prueba acotada con las etapas de `rust-rapido` (V200).
fn acotado(opciones: &Opciones) -> bool { opciones.filtro.is_some() && !opciones.completa }

/// Etapas de prueba pendientes: un filtro acotado corre las de `pruebas_con_filtro`.
fn pendientes_de(plan: &Plan, opciones: &Opciones) -> Vec<Etapa> {
    if acotado(opciones) { plan.pruebas_con_filtro() } else { plan.pruebas_pendientes() }
}

/// No hay pruebas pendientes: si el análisis sí falta, se dice cómo cerrarlo. Una prueba
/// filtrada acotada con sus etapas verdes ya está al día aunque el nivel pida más (V200).
fn sin_pruebas(plan: &Plan, pendientes: &[Etapa]) -> i32 {
    println!("{}", plan.resumen_pruebas_de(pendientes));
    if pendientes.is_empty() && (!plan.pruebas_pendientes().is_empty() || plan.analisis_cubierto()) { 0 } else {
        println!("pendiente de análisis: usa `sentinela check --alcance`");
        1
    }
}

/// El `comandos.gate` de la ficha del proyecto, si lo declara (SG-8).
fn gate_de(opciones: &Opciones) -> Option<String> {
    let id = opciones.proyecto.clone().unwrap_or_else(|| "proyecto".to_owned());
    let registro = sentinela_base::ficha::Registro::leer().ok()?;
    let ficha = registro.por_id(&id)?;
    let gate = ficha.comandos.get("gate")?;
    let gate = gate.trim();
    (!gate.is_empty()).then(|| gate.to_owned())
}

/// Corre el gate de la ficha bajo el candado y firma las etapas pendientes si pasa (SG-8).
fn correr_gate(opciones: &Opciones, plan: &Plan, pendientes: &[Etapa], gate: &str, version: &str) -> i32 {
    let adaptada = gate_para_taller(gate);
    eprintln!("sentinela: gate de la ficha en el taller: {adaptada}");
    let linea = format!(
        "export PATH=\"$HOME/.cargo/bin:$HOME/.local/share/fnm/aliases/default/bin:$PATH\" XWIN_CACHE_DIR=~/.local/share/cargo-xwin; cd {} && {}",
        cita(&opciones.dir_remoto), adaptada,
    );
    let con_lld = !adaptada.contains("windows") && !adaptada.contains("xwin");
    let mut cmd_gate = std::process::Command::new(&opciones.lock);
    cmd_gate.args(["bash", "-lc", &linea]);
    entorno_taller(&mut cmd_gate, &opciones.target, &proyecto_de(opciones));
    sentinela_taller::comandos::aplicar_prefijo_rustc(&mut cmd_gate, con_lld);
    let estado = cmd_gate.status();
    match estado {
        Ok(s) if s.success() => {}
        Ok(_) => return 1,
        Err(e) => { eprintln!("sentinela: no se pudo ejecutar {}: {e}", opciones.lock); return 2; }
    }
    if let Err(e) = firmar(opciones, plan, pendientes, version) {
        eprintln!("sentinela: sello no guardado: {e}");
    }
    0
}

fn gate_para_taller(gate: &str) -> String {
    gate.replace("sentinela cargo ", "cargo ")
}

/// SG-169: `cm-heavy` debe saber el proyecto real para atribuir `esperas.log` (no `dev`).
fn entorno_taller(cmd: &mut std::process::Command, target: &str, proyecto: &str) {
    cmd.env("CARGO_TARGET_DIR", target).env("CM_HEAVY_PROYECTO", proyecto);
}

fn proyecto_de(opciones: &Opciones) -> String {
    opciones.proyecto.clone().filter(|p| !p.is_empty())
        .or_else(|| Path::new(&opciones.dir_remoto).file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "proyecto".to_owned())
}

fn calcular(opciones: &Opciones, version: &str) -> anyhow::Result<Plan> {
    if let Some(ruta) = &opciones.alcance {
        let manifiesto = Manifiesto::leer(ruta)?;
        return Ok(plan::desde_manifiesto(&manifiesto, &opciones.raiz, version));
    }
    let proyecto = opciones.proyecto.clone().unwrap_or_else(|| "proyecto".to_owned());
    plan::desde_arbol(&opciones.raiz, &proyecto, version, Nivel::Completo)
}

/// SG-90: sonda sin espera al candado del taller (misma señal 76 que usa el desborde
/// de `cargo`): `true` si `cm-heavy` está ocupado ahora mismo.
fn cm_ocupado(lock: &str, proyecto: &str) -> bool {
    std::process::Command::new(lock)
        .env("CM_HEAVY_SIN_ESPERA", "1")
        .env("CM_HEAVY_PROYECTO", proyecto)
        .args(["bash", "-lc", "true"])
        .status()
        .map(|s| s.code() == Some(76))
        .unwrap_or(false)
}

/// SG-90: target frío = el directorio no existe o está vacío (nada compilado que reusar).
fn target_frio(target: &str) -> bool {
    std::fs::read_dir(target).map(|mut d| d.next().is_none()).unwrap_or(true)
}

/// SG-90: intenta correr la etapa en el pool. `Some(rc)` = ejecutada fuera (0 verde,
/// otro = su código, sin reintentar en el taller); `None` = corre en el taller como hoy.
fn intentar_pool(opciones: &Opciones, args: &[String]) -> Option<i32> {
    let proyecto = match &opciones.alcance {
        Some(ruta) => Manifiesto::leer(ruta).ok()?.proyecto,
        None => opciones.proyecto.clone()?,
    };
    let raiz = Path::new(&opciones.dir_remoto);
    let ctx = sentinela_taller::contexto::Contexto::nuevo(raiz.parent()).ok()?;
    let ocupado = cm_ocupado(&opciones.lock, &proyecto);
    let frio = target_frio(&opciones.target);
    match sentinela_taller::overflow::despachar_etapa(&ctx, &proyecto, raiz, args, ocupado, frio) {
        Some(Ok(rc)) => Some(rc),
        Some(Err(e)) => { eprintln!("sentinela: el pool de la etapa falló ({e}); corre en el taller"); None }
        None => None,
    }
}

/// Corre una etapa con el entorno del wrapper. `Err(codigo)` si falla lo que se mide.
fn correr(opciones: &Opciones, plan: &Plan, etapa: Etapa) -> Result<(), i32> {
    if etapa == Etapa::Tsc { return correr_tsc(opciones, plan); }
    let args = argumentos(opciones, plan, etapa);
    // SG-90: con la 66 ocupada o el target frío, la etapa sin BD desborda al pool en vez
    // de esperar la cola; el bucle firma el sello al volver igual que hoy.
    if matches!(etapa, Etapa::CargoCheck | Etapa::TestsCrate | Etapa::Clippy) {
        if let Some(rc) = intentar_pool(opciones, &args) {
            return if rc == 0 { Ok(()) } else { Err(rc) };
        }
    }
    eprintln!("sentinela: {etapa} en el taller…", etapa = etapa.etiqueta());
    // `cm-heavy` es el envoltorio del taller: sin él, dos builds pisan el mismo target. Se pasa por
    // `bash -lc` para tener el PATH del login (cargo vive en `~/.cargo/bin`, node en `~/.local/bin`),
    // que el ssh no interactivo no trae.
    // `dir_remoto` se cita: la réplica de `PROYECTO TASKS` lleva espacio en el nombre.
    let mut linea = format!("cd {} && ", cita(&opciones.dir_remoto));
    linea.push_str(&args.join(" "));
    let mut cmd_run = std::process::Command::new(&opciones.lock);
    cmd_run.args(["bash", "-lc", &linea]);
    entorno_taller(&mut cmd_run, &opciones.target, &proyecto_de(opciones));
    sentinela_taller::comandos::aplicar_prefijo_rustc(&mut cmd_run, sentinela_taller::comandos::rustflags_lld_aplica(&args));
    let estado = cmd_run.status();
    match estado {
        Ok(s) if s.success() => Ok(()),
        Ok(_) => Err(1),
        Err(e) => {
            eprintln!("sentinela: no se pudo ejecutar {}: {e}", opciones.lock);
            Err(2)
        }
    }
}

/// `tsc --noEmit` en cada front. No pasa por `cm-heavy`: no compila Rust ni toca el target.
fn correr_tsc(opciones: &Opciones, plan: &Plan) -> Result<(), i32> {
    let raiz = Path::new(&opciones.dir_remoto);
    let fronts = plan.stack.fronts(raiz);
    if fronts.is_empty() {
        eprintln!("sentinela: front-rapido sin `package.json` en la réplica; no hay tsc que correr");
        return Err(2);
    }
    for front in fronts {
        eprintln!("sentinela: tsc en {}…", front_relativo(raiz, &front));
        // `bash -lc` con el node de fnm delante: el ssh no interactivo no trae `npx` en el PATH.
        let orden = format!(
            "cd {} && {}npx tsc --noEmit",
            cita(&front.display().to_string()),
            sentinela_taller::paquete::comandos::PATH_NODE,
        );
        match std::process::Command::new("bash").args(["-lc", &orden]).status() {
            Ok(s) if s.success() => {}
            Ok(_) => return Err(1),
            Err(e) => {
                eprintln!("sentinela: no se pudo ejecutar bash: {e}");
                return Err(2);
            }
        }
    }
    Ok(())
}

fn argumentos(opciones: &Opciones, plan: &Plan, etapa: Etapa) -> Vec<String> {
    match etapa {
        Etapa::Analisis | Etapa::Tsc => Vec::new(),
        // `--tests` y no `--all-targets`: benches y ejemplos no son lo que el gate mide y doblan el tiempo.
        Etapa::CargoCheck => vec!["cargo".into(), "check".into(), "--tests".into()],
        Etapa::TestsCrate => {
            // Solo los crates que tocó el cambio; el resto ya quedó verde en su corrida.
            let crates = sentinela_alcance::clasificador::crates_tocados(&plan.huella.rutas);
            let mut v: Vec<String> = vec!["cargo".into(), "test".into()];
            for c in crates { v.push("-p".into()); v.push(c); }
            // El filtro del agente manda; sin él, el módulo tocado: la suite entera no cabe en 60 s.
            let filtro = opciones.filtro.clone()
                .or_else(|| sentinela_alcance::clasificador::filtro_de_modulo(&plan.huella.rutas));
            if let Some(filtro) = filtro { v.push(filtro); }
            v
        }
        Etapa::Clippy => vec!["cargo".into(), "clippy".into(), "--all-targets".into(), "--".into(), "-D".into(), "warnings".into()],
        Etapa::SuiteCompleta => vec!["cargo".into(), "test".into(), "--workspace".into()],
    }
}

fn firmar(opciones: &Opciones, plan: &Plan, verdes: &[Etapa], version: &str) -> anyhow::Result<()> {
    let proyecto = match &opciones.alcance {
        Some(ruta) => Manifiesto::leer(ruta)?.proyecto,
        None => opciones.proyecto.clone().unwrap_or_else(|| "proyecto".to_owned()),
    };
    cache::anotar(
        &proyecto, &plan.huella.valor, &plan.huella.commit, &plan.huella.rama,
        plan.nivel, verdes, version,
    ).map(|_| ())
}

/// Ruta de un front del proyecto sin el prefijo de la raíz (para `cd` dentro de la réplica).
pub fn front_relativo(raiz: &Path, front: &Path) -> String {
    front.strip_prefix(raiz).unwrap_or(Path::new(".")).to_string_lossy().replace('\\', "/")
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use std::time::Duration;

    #[test]
    fn el_aviso_de_lentitud_se_dispara_solo_por_encima_de_30_s() {
        assert!(aviso_lento(Etapa::TestsCrate, Duration::from_secs(31)).is_some());
        assert!(aviso_lento(Etapa::SuiteCompleta, Duration::from_secs(30)).is_none());
        assert!(aviso_lento(Etapa::TestsCrate, Duration::from_secs(29)).is_none());
        assert!(aviso_lento(Etapa::CargoCheck, Duration::from_secs(90)).is_none(),
            "compilar lento no es un test lento");
        assert_eq!(gate_para_taller("sentinela cargo check --tests && npm run typecheck"), "cargo check --tests && npm run typecheck");
    }

    #[test]
    fn sg169_cm_heavy_recibe_proyecto_real() {
        let mut cmd = std::process::Command::new("cm-heavy");
        entorno_taller(&mut cmd, "/var/tmp/glory-target/sentinela_main", "sentinela");
        let envs: Vec<(String, Option<String>)> = cmd.get_envs()
            .map(|(k, v)| (k.to_string_lossy().into_owned(), v.map(|v| v.to_string_lossy().into_owned())))
            .collect();
        assert!(envs.contains(&("CM_HEAVY_PROYECTO".to_owned(), Some("sentinela".to_owned()))), "{envs:?}");
        assert!(envs.contains(&("CARGO_TARGET_DIR".to_owned(), Some("/var/tmp/glory-target/sentinela_main".to_owned()))), "{envs:?}");
    }

    #[test]
    fn v178_aviso_de_completa_con_alcance_docs_nombra_manifiesto_y_check_all() {
        let base = Manifiesto { huella: "0123456789abcdef".repeat(4), commit: "abc".to_owned(), rama: "main".to_owned(), proyecto: "demo".to_owned(), nivel: Nivel::Docs, version: "1.0.0".to_owned(), rutas: vec!["README.md".to_owned()], lineas_nuevas: Default::default() };
        let plan = plan::desde_manifiesto(&base, Path::new("."), "1.0.0");
        let ruta = Path::new("C:/tmp/v178/alcance.json");
        let aviso = aviso_completa_docs(&plan, Some(ruta), true).unwrap_or_default();
        assert!(aviso.contains("alcance.json") && aviso.contains("check --all"), "{aviso}");
        assert!(aviso_completa_docs(&plan, Some(ruta), false).is_none(), "sin --completa no avisa");
        let completo = Manifiesto { nivel: Nivel::Completo, ..base };
        let plan_completo = plan::desde_manifiesto(&completo, Path::new("."), "1.0.0");
        assert!(aviso_completa_docs(&plan_completo, Some(ruta), true).is_none(), "un alcance completo no avisa");
    }

    fn opciones_v200(filtro: Option<&str>, completa: bool) -> Opciones {
        Opciones { alcance: None, raiz: PathBuf::from("."), proyecto: Some("v200-prueba".to_owned()), filtro: filtro.map(str::to_owned), completa, motivo: None, host: String::new(), dir_remoto: String::new(), target: String::new(), target_base: String::new(), lock: String::new(), en_taller: true }
    }

    #[test]
    fn v200_un_filtro_corre_las_etapas_acotadas_y_no_clippy_ni_la_suite() {
        let m = Manifiesto { huella: "0".repeat(64), commit: "abc".to_owned(), rama: "main".to_owned(), proyecto: "v200-prueba".to_owned(), nivel: Nivel::Completo, version: "1.0.0".to_owned(), rutas: vec![], lineas_nuevas: Default::default() };
        let plan = plan::desde_manifiesto(&m, Path::new("."), "1.0.0");
        let filtro = opciones_v200(Some("layout"), false);
        assert_eq!(pendientes_de(&plan, &filtro), vec![Etapa::CargoCheck, Etapa::TestsCrate]);
        assert_eq!(pendientes_de(&plan, &opciones_v200(None, false)), vec![Etapa::Clippy, Etapa::SuiteCompleta]);
        assert_eq!(pendientes_de(&plan, &opciones_v200(Some("layout"), true)), vec![Etapa::Clippy, Etapa::SuiteCompleta], "--completa manda");
        assert!(acotado(&filtro) && !acotado(&opciones_v200(Some("layout"), true)));
    }
}
