/*! Lo que hay que dejar listo en el taller antes de arrancar un solo proceso.

[por que este orden y no otro] Decidido el 2026-10-14 y conservado aquí: '.env' y base primero (el
proceso lee su entorno al nacer), luego dependencias y precompilado, luego el front, y solo al final
los binarios publicados. Si el front se construyera antes del binario, un fallo del build dejaría
una sesión arrancando un 'dist' viejo; si los binarios se publicaran antes de compilar, se copiaría
el ejecutable de la vez anterior con fecha nueva.

[SG-63: solape sin romper lo anterior] El front y el precompilado corren en paralelo (hilos con ssh
propio), pero publicar y arrancar siguen esperando a que los dos terminen bien: el orden observable
no cambia, solo se deja de esperar en serie. Y si la huella del binario o del dist publicados
coincide con la del árbol actual, ese paso se salta entera: un 'stop'+'up' sin cambios ya no
recompila en frío ni pasa por cm-heavy.

[por que cada paso falla cerrado] Un 'up' que sigue tras un 'npm ci' roto arranca un servidor que no
compila, y el error aparece como un 500 tres capas más abajo. Cada paso dice qué falló y corta. */

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::Instant;

use crate::comandos;
use crate::contexto::Contexto;
use crate::entorno::{self, EnvRemotoListo};
use crate::ficha::{Argv, EnvRemoto, Ficha, Modo};
use crate::rutas::Rutas;
use crate::transporte;
use crate::{cita, uso};

use super::huella;

/// Carpeta del front que Vite usa por defecto y dónde deja el build.
const FRONT: &str = "frontend";
const DIST_FRONT: &str = "frontend/dist";

/// Carpeta del front según la ficha (`build.front`, o el padre de `distFront`); `frontend` si no hay nada (SG-68 REV-04).
fn carpeta_front(ficha: &Ficha) -> String {
    ficha.build.as_ref().map(|b| b.carpeta_front()).unwrap_or_else(|| FRONT.to_owned())
}

// SG-87: la glibc de la VM se lee viva de `overflow.log` (última fila `glibc-vm` de una corrida
// Colab real); sin medida no se baja ningún binario de Colab a la 66 (falla cerrado a compilar aquí).

/// Opciones de preparación que llegan de 'sentinela up'.
#[derive(Debug, Clone, Copy, Default)]
pub struct OpcionesPrep {
    /// No compila el Rust: exige el binario ya publicado.
    pub sin_compilar: bool,
    /// Ignora las huellas: recompila Rust y front aunque parezcan al día.
    pub forzar_build: bool,
}

/// Lo que el arranque necesita del paso de preparación.
pub struct Preparado {
    pub env: BTreeMap<String, String>,
    pub nombre_bd: Option<String>,
    pub botones: Vec<Argv>,
}

/// Resultado de la sonda agrupada: lo que la 66 ya tiene hecho.
#[derive(Debug, Default)]
struct Sonda {
    rustc: String,
    sccache: bool,
    glibc: Option<(u32, u32)>,
    target_frio: bool,
    bins_existe: Vec<bool>,
    bins_huella: Vec<String>,
    front_index: bool,
    front_huella: String,
}

fn sonda_de(mapa: &BTreeMap<String, String>, nbins: usize) -> Sonda {
    let leer = |k: &str| mapa.get(k).cloned().unwrap_or_default();
    let rustc = leer("rustc");
    Sonda {
        rustc: if rustc.is_empty() { "sin-version-remota".to_owned() } else { rustc },
        sccache: leer("sccache") == "1",
        glibc: comandos::version_glibc(&leer("glibc")),
        target_frio: leer("target_frio") != "0",
        bins_existe: (0..nbins).map(|i| leer(&format!("bin{i}_existe")) == "1").collect(),
        bins_huella: (0..nbins).map(|i| leer(&format!("bin{i}_huella"))).collect(),
        front_index: leer("front_index") == "1",
        front_huella: leer("front_huella"),
    }
}

/// ¿Están publicados todos los binarios con la huella de esta fuente?
fn huellas_coinciden(existe: &[bool], guardadas: &[String], local: &str) -> bool {
    !existe.is_empty()
        && existe.iter().zip(guardadas.iter()).all(|(e, g)| *e && g.trim() == local)
}

/// ¿Debe intentarse el frío en Colab antes que en la 66? (SG-74: si el binario publicado falta,
/// el `target` reciente no promete un incremental rápido —p. ej. quedó tocado por builds rotos—
/// y el pool de 8 vCPU compila frío sin retener `cm-heavy`; si Colab no entrega, se sigue en la 66.)
fn frio_para_colab(sonda: &Sonda) -> bool {
    sonda.target_frio || sonda.bins_existe.iter().any(|e| !e)
}

/// Binario candidato a compilar en Colab: una sola orden 'cargo build' con '--bin' (o un único
/// binario publicado conocido). Cualquier otra forma compila en la 66, como hasta ahora.
fn binario_colab_candidato(precompilar: &[Argv], bins: &[String]) -> Option<String> {
    if precompilar.len() != 1 { return None; }
    let argv = &precompilar[0];
    if argv.first().map(String::as_str) != Some("cargo") || !argv.iter().any(|a| a == "build") { return None; }
    if let Some(pos) = argv.iter().position(|a| a == "--bin") {
        return argv.get(pos + 1).cloned();
    }
    if let Some(a) = argv.iter().find(|a| a.starts_with("--bin=")) {
        return Some(a.trim_start_matches("--bin=").to_owned());
    }
    match bins {
        [uno] => Some(uno.clone()),
        _ => None,
    }
}

/// Segmento de ruta tal como lo calcula el overflow para la VM de Colab.
fn segmento_colab(id: &str) -> String {
    let limpia: String = id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' { c } else { '-' }).collect();
    limpia.replace("..", "-")
}

/// Baja el binario recién compilado en alguna sesión del pool de Colab a 'taller/_bin' de la 66:
/// prueba cada sesión, valida ELF y que sus símbolos glibc resuelven aquí, y publica con el
/// mismo mv atómico que la copia desde el target local.
fn descargar_binario_colab(ctx: &Contexto, ficha: &Ficha, bin: &str) -> bool {
    let Ok(fin) = comandos::ruta_bin_remota_con(&ctx.ajustes.dir_remoto, &ficha.id, bin) else { return false };
    let Some((dir_bin, _)) = fin.rsplit_once('/') else { return false };
    let tmp = format!("{dir_bin}/.{bin}.nuevo");
    let origen = format!("/content/target/{}/debug/{bin}", segmento_colab(&ficha.id));
    let mut sesiones: Vec<String> = crate::overflow::colab::sesiones_desde(&ctx.taller.overflow.trabajadores);
    if sesiones.is_empty() { sesiones = vec!["taller-cpu".to_owned(), "taller-cpu-2".to_owned()]; }
    let q = |ruta: &str| cita::cita_remota(ruta).unwrap_or_else(|_| cita::cita(ruta));
    for sesion in &sesiones {
        let orden = format!(
            "export PATH=\"$HOME/.local/bin:$HOME/.cargo/bin:$PATH\" PYTHON_KEYRING_BACKEND=keyrings.alt.file.PlaintextKeyring; mkdir -p {} && colab download -s {} {} {} && test -s {} && head -c 4 {} | od -An -tx1 | grep -q '7f.*45.*4c.*46' && ! ldd {} 2>&1 | grep -q 'not found' && chmod +x {} && mv -f {} {}",
            q(dir_bin), cita::cita(sesion), cita::cita(&origen), q(&tmp), q(&tmp), q(&tmp), q(&tmp), q(&tmp), q(&tmp), q(&fin),
        );
        if transporte::correr(&ctx.ajustes.host, &orden, &[], &ctx.ajustes).map(|s| s.codigo == 0).unwrap_or(false) {
            return true;
        }
    }
    false
}

/// Imprime un paso con su duración y lo deja en motores.log (SG-63: 'up' visible y medido).
fn registrar_paso(id: &str, etiqueta: &str, dur_s: u64, ok: bool) {
    eprintln!("[up {id}] {etiqueta}: {dur_s}s");
    uso::registrar_motor("66", id, etiqueta, if ok { "ok" } else { "error" }, dur_s, 0, 0, 0.0);
}

/// Prepara el taller. 'modo' decide si se construye el front y a dónde va el '.env' del front.
pub fn preparar(ctx: &Contexto, ficha: &Ficha, rutas: &Rutas, rama: &str, modo: Modo, op: &OpcionesPrep) -> anyhow::Result<Preparado> {
    let raiz = ctx.raiz(ficha);
    let toml = entorno::cargo_toml(&raiz);
    // SG-93: un proyecto SQLite embebido declara su propia DATABASE_URL: sin base del taller.
    // SG-97: bdSqlite (ficha) y bd=false/bdSqlite (registro) son un solo interruptor.
    let sin_bd_taller = ficha.bd_sqlite.unwrap_or(false) || ctx.taller.proyectos.get(&ficha.id).is_some_and(|p| p.bd == Some(false) || p.bd_sqlite == Some(true));
    let bd = (!ctx.taller.bd.usuario.is_empty() && !sin_bd_taller)
        .then_some((ctx.taller.bd.usuario.as_str(), ctx.taller.bd.socket.as_str()));
    let (env, nombre_bd) = entorno::entorno(toml.as_deref(), rama, None, &ficha.env, bd)?;
    let url_bd = nombre_bd.as_deref().map(|n| entorno::url_base(&ctx.taller.bd.usuario, &ctx.taller.bd.socket, n));

    let contenido_env = leer_env(ficha, &raiz, url_bd.as_deref())?;
    let t_env = Instant::now();
    eprintln!("[up {}] env/base…", ficha.id);
    if let Some(nombre) = &nombre_bd {
        crear_base(ctx, nombre)?;
    }
    if let Some(contenido) = &contenido_env {
        let ruta = format!("{}/.env", rutas.dir_remoto);
        transporte::escribir_archivo(&ctx.ajustes, &ruta, contenido)?;
        escribir_env_front(ctx, ficha, rutas, &raiz, contenido, modo)?;
    }
    registrar_paso(&ficha.id, "env", t_env.elapsed().as_secs(), true);

    // Sonda agrupada (un ssh): huellas guardadas, rustc/sccache/glibc de la 66 y frialdad del target.
    let bins = bins_de_botones(ficha, &raiz, modo);
    let dist_front: Option<String> = if modo == Modo::Build {
        ficha.build.as_ref().map(|b| b.dist_front.clone().unwrap_or_else(|| DIST_FRONT.to_owned()))
    } else { None };
    let sonda = match super::remoto(&ctx.ajustes, &comandos::orden_sonda_huellas(&rutas.dir_remoto, &rutas.target, &ficha.id, &bins, dist_front.as_deref())) {
        Ok(salida) => sonda_de(&comandos::parsear_sonda_huellas(&salida), bins.len()),
        Err(e) => {
            eprintln!("[up {}] sonda de huellas no disponible ({e}); no se salta nada", ficha.id);
            Sonda { target_frio: true, ..Default::default() }
        }
    };

    let hay_cargo = ficha.precompilar.iter().any(|a| a.first().map(String::as_str) == Some("cargo"));
    let huella_rust_local = if hay_cargo && !bins.is_empty() {
        Some(huella::huella_rust(&raiz, &sonda.rustc))
    } else { None };
    let saltar_rust = !op.forzar_build && huella_rust_local.as_deref().is_some_and(|h| huellas_coinciden(&sonda.bins_existe, &sonda.bins_huella, h));
    let argv_front = ficha.build.as_ref().map(|b| b.construir_front.iter().map(|p| p.join(" ")).collect::<Vec<_>>().join("; ")).unwrap_or_default();
    let huella_front_local = dist_front.as_deref().map(|d| huella::huella_front(&raiz, d, &argv_front));
    let saltar_front = !op.forzar_build && dist_front.is_some()
        && sonda.front_index
        && huella_front_local.as_deref().is_some_and(|h| sonda.front_huella.trim() == h);

    if op.sin_compilar && !bins.is_empty() && !sonda.bins_existe.iter().all(|e| *e) {
        anyhow::bail!("--sin-compilar pero {} no tiene publicados todos sus binarios en ~/taller/_bin: quita --sin-compilar para compilarlos", ficha.id);
    }

    asegurar_dependencias(ctx, ficha, rutas)?;

    // Front y precompilado en solape: dos ssh concurrentes, publicación solo al terminar ambos.
    let debe_front = modo == Modo::Build && !saltar_front;
    let (res_pre, res_front) = std::thread::scope(|s| {
        let front_h = debe_front.then(|| s.spawn(|| {
            let t = Instant::now();
            eprintln!("[up {}] front…", ficha.id);
            let res = construir_front(ctx, ficha, rutas, &raiz);
            registrar_paso(&ficha.id, "front", t.elapsed().as_secs(), res.is_ok());
            res
        }));
        let res_pre = ejecutar_precompilar(ctx, ficha, rutas, &raiz, &env, &sonda, &bins, saltar_rust, op);
        let res_front = match front_h {
            Some(h) => h.join().unwrap_or_else(|_| Err(anyhow::anyhow!("el hilo del front entró en pánico"))),
            None => Ok(()),
        };
        (res_pre, res_front)
    });
    let (ya_publicados, rust_ejecutado) = res_pre?;
    res_front?;
    if saltar_front {
        registrar_paso(&ficha.id, "front", 0, true);
        eprintln!("[up {}] front: saltado (huella al día)", ficha.id);
    }

    let t_pub = Instant::now();
    let botones = publicar_botones(ctx, ficha, rutas, &raiz, modo, &ya_publicados)?;
    registrar_paso(&ficha.id, "publicar", t_pub.elapsed().as_secs(), true);

    // Huellas nuevas: solo tras compilar y publicar bien. Si escribirlas falla no se aborta el
    // arranque: el próximo 'up' simplemente no tendrá atajo y recompilará.
    if rust_ejecutado {
        if let Some(h) = &huella_rust_local {
            guardar_huella_rust(ctx, &ficha.id, &bins, h);
        }
    }
    if debe_front {
        guardar_huella_front(ctx, rutas, dist_front.as_deref(), huella_front_local.as_deref(), &ficha.id);
    }
    Ok(Preparado { env, nombre_bd, botones })
}

fn guardar_huella_rust(ctx: &Contexto, id: &str, bins: &[String], h: &str) {
    for bin in bins {
        let Ok(ruta) = comandos::ruta_huella_rust_remota(id, bin) else { continue };
        if let Err(e) = transporte::escribir_archivo(&ctx.ajustes, &ruta, &format!("{h}\n")) {
            eprintln!("[up {id}] aviso: no pude guardar la huella de {bin} ({e})");
        }
    }
}

fn guardar_huella_front(ctx: &Contexto, rutas: &Rutas, dist: Option<&str>, huella: Option<&str>, id: &str) {
    let (Some(d), Some(h)) = (dist, huella) else { return };
    let ruta = comandos::ruta_huella_front_remota(&rutas.dir_remoto, d);
    if let Err(e) = transporte::escribir_archivo(&ctx.ajustes, &ruta, &format!("{h}\n")) {
        eprintln!("[up {id}] aviso: no pude guardar la huella del front ({e})");
    }
}

/// OVFAIL: intento del precompilar frío en el pool. `Ok(Some(..))` = binario entregado; `Ok(None)` =
/// toca caer a la 66; `Err` = error de código (determinista: no se reintenta en la 66).
fn intento_en_pool(ctx: &Contexto, ficha: &Ficha, raiz: &Path, bins: &[String]) -> anyhow::Result<Option<(Vec<String>, bool)>> {
    use crate::overflow::preparacion::{TrasPool, tras_pool};
    let Some(bin) = binario_colab_candidato(&ficha.precompilar, bins) else { return Ok(None); };
    let argv = &ficha.precompilar[0];
    let t = Instant::now();
    eprintln!("[up {}] precompilar frío en Colab ({}…): no retiene cm-heavy", ficha.id, argv.join(" "));
    let linea = format!("export SQLX_OFFLINE=true CARGO_INCREMENTAL=0; {}", crate::cita::unir(argv));
    let comando_colab = vec!["bash".to_owned(), "-lc".to_owned(), linea];
    let r = crate::overflow::colab::correr_run_en_colab_detalle(ctx, &ficha.id, raiz, &comando_colab, None, false, false, &[]);
    match tras_pool(&r, r.rc == 0 && descargar_binario_colab(ctx, ficha, &bin)) {
        TrasPool::Entregado => {
            registrar_paso(&ficha.id, "precompilar-colab", t.elapsed().as_secs(), true);
            Ok(Some((vec![bin], true)))
        }
        // OVFAIL: un error de compilación es determinista; reintentarlo en la 66 repite el fallo y ocupa cm-heavy.
        TrasPool::FalloDeCodigo { rc, detalle } => anyhow::bail!(
            "precompilar falló en el pool con errores de código (rc {rc}); no se reintenta en {}:\n{detalle}", ctx.ajustes.host),
        TrasPool::CaerALa66(motivo) => {
            eprintln!("[up {}] precompilar: el pool no entregó el binario ({motivo}); sigo en {} con cm-heavy", ficha.id, ctx.ajustes.host);
            Ok(None)
        }
    }
}

/// Ejecuta (o salta, o desborda a Colab) el precompilado; devuelve los binarios que ya quedaron
/// publicados por la vía de Colab y si el Rust se compiló en esta corrida.
#[allow(clippy::too_many_arguments)]
fn ejecutar_precompilar(
    ctx: &Contexto, ficha: &Ficha, rutas: &Rutas, raiz: &Path, env: &BTreeMap<String, String>,
    sonda: &Sonda, bins: &[String], saltar_rust: bool, op: &OpcionesPrep,
) -> anyhow::Result<(Vec<String>, bool)> {
    if ficha.precompilar.is_empty() { return Ok((Vec::new(), false)); }
    if op.sin_compilar {
        registrar_paso(&ficha.id, "precompilar", 0, true);
        eprintln!("[up {}] precompilar: saltado (--sin-compilar)", ficha.id);
        return Ok((Vec::new(), false));
    }
    if saltar_rust {
        registrar_paso(&ficha.id, "precompilar", 0, true);
        eprintln!("[up {}] precompilar: saltado (huella Rust al día)", ficha.id);
        return Ok((Vec::new(), false));
    }
    // Frío en Colab (SG-63 Fase 2): una sola orden de build, target frío en la 66 y glibc
    // compatible (la de la 66 no más vieja que la de la VM). COLABGLIBC: si la puerta deniega, se avisa.
    if frio_para_colab(sonda) && binario_colab_candidato(&ficha.precompilar, bins).is_some() && crate::overflow::preparacion::colab_frio_permite(&ficha.id, &ctx.ajustes, sonda.glibc) {
        if let Some(r) = intento_en_pool(ctx, ficha, raiz, bins)? { return Ok(r); }
    }
    let mut alguno = false;
    for argv in &ficha.precompilar {
        let orden = comandos::orden_precompilar(&rutas.dir_remoto, &rutas.dir_logs, &rutas.target, &ficha.id, argv, env, &ctx.ajustes.lock, sonda.sccache);
        let t = Instant::now();
        eprintln!("[up {}] precompilar ({})…", ficha.id, argv.join(" "));
        let res = correr_largo(ctx, &orden, "precompilar");
        registrar_paso(&ficha.id, "precompilar", t.elapsed().as_secs(), res.is_ok());
        res?;
        alguno = true;
    }
    Ok((Vec::new(), alguno))
}

/// Contenido del '.env' remoto, o 'None' si la ficha no pide copiar nada.
///
/// [por que se valida antes de escribir] Si falta una clave pedida, escribir el archivo parcial
/// arrancaría el proceso con el entorno incompleto y el fallo saldría lejos de su causa.
fn leer_env(ficha: &Ficha, raiz: &Path, url_bd: Option<&str>) -> anyhow::Result<Option<String>> {
    let Some(pedido) = &ficha.env_remoto else { return Ok(None); };
    let ruta = raiz.join(".env");
    let texto = std::fs::read_to_string(&ruta)
        .map_err(|e| anyhow::anyhow!("envRemoto pide copiar {} y no se pudo leer: {e}", ruta.display()))?;
    let EnvRemotoListo { contenido, faltan } = entorno::filtrar_env(&texto, pedido, url_bd);
    if !faltan.is_empty() {
        anyhow::bail!("envRemoto: faltan en {}: {}", ruta.display(), faltan.join(", "));
    }
    if matches!(pedido, EnvRemoto::Todo(t) if t != "todo") {
        anyhow::bail!("envRemoto desconocido en la ficha de {}: solo \"todo\" o una lista", ficha.id);
    }
    Ok(Some(contenido))
}

/// 'frontend/.env.local' con las 'VITE_*'.
///
/// [por que en build solo con 'autologinDev'] Ese archivo lleva credenciales de dev y 'vite build'
/// las hornearía en el bundle. La excepción es el dev público del taller, que las necesita para la
/// auto-entrada; la ficha la declara.
fn escribir_env_front(ctx: &Contexto, ficha: &Ficha, rutas: &Rutas, raiz: &Path, contenido: &str, modo: Modo) -> anyhow::Result<()> {
    let autologin = ficha.build.as_ref().is_some_and(|b| b.autologin_dev);
    if modo == Modo::Build && !autologin { return Ok(()); }
    let carpeta = carpeta_front(ficha);
    // sentinela-ok(path-join-sin-canonicalize): la carpeta viene de la ficha local del proyecto, no de entrada externa
    if !raiz.join(&carpeta).is_dir() { return Ok(()); }
    let Some(front) = entorno::filtrar_env_front(contenido, autologin) else { return Ok(()); };
    transporte::escribir_archivo(&ctx.ajustes, &format!("{}/{carpeta}/.env.local", rutas.dir_remoto), &front)
}

/// Crea la base de la rama y, si está vacía, le clona el esquema de la de trabajo.
fn crear_base(ctx: &Contexto, nombre: &str) -> anyhow::Result<()> {
    let crear = crate::base::orden_crear(&ctx.taller.bd, nombre);
    super::remoto(&ctx.ajustes, &format!("bash -lc {}", crate::cita::cita(&crear)))
        .map_err(|e| anyhow::anyhow!("base {nombre} no disponible en {}: {e}", ctx.ajustes.host))?;
    Ok(())
}

/// Botones ya resueltos a (binario, orden original) para los 'cargo run' de la ficha.
fn resueltos_de_botones(ficha: &Ficha, raiz: &Path, modo: Modo) -> Vec<Option<(String, Argv)>> {
    let botones = ficha.botones(modo);
    let leer = |ruta: &Path| std::fs::read_to_string(ruta).ok();
    botones.iter().map(|boton| {
        if !crate::binario::es_cargo_run(boton) { return None; }
        crate::binario::nombre_binario(boton, raiz, &leer).ok().flatten().map(|(bin, _paquete)| (bin, boton.clone()))
    }).collect()
}

/// Binarios publicados que este modo necesita (sin duplicados).
fn bins_de_botones(ficha: &Ficha, raiz: &Path, modo: Modo) -> Vec<String> {
    let mut vistos: BTreeSet<String> = BTreeSet::new();
    resueltos_de_botones(ficha, raiz, modo).into_iter().flatten().map(|(b, _)| b).filter(|b| vistos.insert(b.clone())).collect()
}

/// Resuelve el binario de cada 'cargo run', lo publica y reescribe el botón.
///
/// [por que se publica fuera del target] Un servidor que corre desde '/var/tmp/glory-target' impide
/// que 'cm-sweep' pode ese target: el ejecutable se protege a sí mismo para siempre.
/// 'ya_publicados' son los que el offload a Colab ya dejó en '_bin': no se copian del target local.
fn publicar_botones(ctx: &Contexto, ficha: &Ficha, rutas: &Rutas, raiz: &Path, modo: Modo, ya_publicados: &[String]) -> anyhow::Result<Vec<Argv>> {
    let botones = ficha.botones(modo);
    let resueltos = resueltos_de_botones(ficha, raiz, modo);
    let mut bins: Vec<String> = resueltos.iter().flatten().map(|(b, _)| b.clone())
        .filter(|b| !ya_publicados.iter().any(|y| y == b)).collect();
    bins.sort();
    bins.dedup();
    if !bins.is_empty() {
        let debug = format!("{}/debug", rutas.target.trim_end_matches('/'));
        let orden = comandos::publicar_binarios_con(&ctx.ajustes.dir_remoto, &debug, &ficha.id, &bins)?;
        super::remoto(&ctx.ajustes, &orden)
            .map_err(|e| anyhow::anyhow!("no se pudo copiar el binario a ~/taller/_bin ({e})"))?;
    }
    let mut salida = Vec::with_capacity(botones.len());
    for (i, boton) in botones.iter().enumerate() {
        match &resueltos[i] {
            Some((bin, original)) => {
                let ruta = comandos::ruta_bin_remota_con(&ctx.ajustes.dir_remoto, &ficha.id, bin)?;
                salida.push(crate::binario::reescribir_lanzamiento(original, &ruta).unwrap_or_else(|| boton.clone()));
            }
            None => salida.push(boton.clone()),
        }
    }
    Ok(salida)
}

/// SG-162: `npm ci` idempotente por sha256 del lock antes de cualquier build del front; el
/// camino ya-arriba no pasa por `preparar` y antes construía con dependencias viejas.
fn asegurar_dependencias(ctx: &Contexto, ficha: &Ficha, rutas: &Rutas) -> anyhow::Result<()> {
    for sub in &ficha.dependencias {
        let orden = comandos::orden_npm_ci(&rutas.dir_remoto, &rutas.dir_logs, sub, &ficha.id);
        let t = Instant::now();
        eprintln!("[up {}] npm ci ({sub})…", ficha.id);
        let res = correr_largo(ctx, &orden, &format!("npm ci ({sub})"));
        registrar_paso(&ficha.id, "npm-ci", t.elapsed().as_secs(), res.is_ok());
        res?;
    }
    Ok(())
}

/// Rehace solo el front de un proyecto ya arriba (el backend lo sirve desde disco). Con huella
/// al día y 'dist/index.html' presente se salta el build (SG-63), salvo '--forzar-build'.
pub fn construir_front_publico(ctx: &Contexto, ficha: &Ficha, rutas: &Rutas, forzar_build: bool) -> anyhow::Result<()> {
    let raiz = ctx.raiz(ficha);
    let Some(build) = &ficha.build else { return construir_front(ctx, ficha, rutas, &raiz) };
    asegurar_dependencias(ctx, ficha, rutas)?;
    let dist = build.dist_front.as_deref().unwrap_or(DIST_FRONT).to_owned();
    let argv_texto = build.construir_front.iter().map(|p| p.join(" ")).collect::<Vec<_>>().join("; ");
    let local = huella::huella_front(&raiz, &dist, &argv_texto);
    if !forzar_build {
        if let Ok(salida) = super::remoto(&ctx.ajustes, &comandos::orden_sonda_huellas(&rutas.dir_remoto, &rutas.target, &ficha.id, &[], Some(&dist))) {
            let mapa = comandos::parsear_sonda_huellas(&salida);
            if mapa.get("front_index").map(String::as_str) == Some("1")
                && mapa.get("front_huella").map(|h| h.trim() == local.as_str()) == Some(true) {
                registrar_paso(&ficha.id, "front", 0, true);
                eprintln!("[up {}] front: saltado (huella al día)", ficha.id);
                return Ok(());
            }
        }
    }
    let t = Instant::now();
    let res = construir_front(ctx, ficha, rutas, &raiz);
    registrar_paso(&ficha.id, "front", t.elapsed().as_secs(), res.is_ok());
    res?;
    if let Err(e) = transporte::escribir_archivo(&ctx.ajustes, &comandos::ruta_huella_front_remota(&rutas.dir_remoto, &dist), &format!("{local}\n")) {
        eprintln!("[up {}] aviso: no pude guardar la huella del front ({e})", ficha.id);
    }
    Ok(())
}

/// Construye el front del modo 'build' y comprueba que dejó su 'index.html'.
fn construir_front(ctx: &Contexto, ficha: &Ficha, rutas: &Rutas, raiz: &Path) -> anyhow::Result<()> {
    let Some(build) = &ficha.build else { return Ok(()); };
    if build.construir_front.is_empty() {
        anyhow::bail!("modo build sin build.construirFront en la ficha de {}: no hay nada que construya el front", ficha.id);
    }
    // [por que se borra el '.env.local' del 'up' anterior] Mutagen ignora '.env*': un archivo de dev
    // escrito antes sobrevive en el taller y 'vite build' hornearía sus credenciales. Con 'autologinDev'
    // es justo lo que se busca, así que se conserva.
    let carpeta = carpeta_front(ficha);
    // sentinela-ok(path-join-sin-canonicalize): la carpeta viene de la ficha local del proyecto, no de entrada externa
    if !build.autologin_dev && raiz.join(&carpeta).is_dir() {
        let _ = transporte::correr(&ctx.ajustes.host,
            &format!("rm -f {}", crate::cita::cita(&format!("{}/{carpeta}/.env.local", rutas.dir_remoto))), &[], &ctx.ajustes);
    }
    for (i, paso) in build.construir_front.iter().enumerate() {
        let orden = comandos::orden_construir_front(&rutas.dir_remoto, &rutas.dir_logs, &ficha.id, paso, &format!("front-{i}"));
        correr_largo(ctx, &orden, &format!("construirFront ({})", paso.join(" ")))?;
    }
    let dist = build.dist_front.as_deref().unwrap_or(DIST_FRONT);
    let existe = transporte::existe(&ctx.ajustes, &format!("{}/{dist}/index.html", rutas.dir_remoto))?;
    if !existe { anyhow::bail!("build.construirFront no dejó {dist}/index.html en {}", ctx.ajustes.host); }
    Ok(())
}

/// Corre una orden cuyo log vive en el taller; el error dice dónde está ese log.
///
/// [por que el 75 tiene frase propia] 'cm-heavy' responde 75 tanto por candado como por falta de
/// RAM o disco. Decir «otro build pesado» cuando falta memoria manda a esperar algo que no cambia.
pub fn correr_largo(ctx: &Contexto, orden: &str, etiqueta: &str) -> anyhow::Result<()> {
    let salida = transporte::correr(&ctx.ajustes.host, orden, &[], &ctx.ajustes)?;
    if salida.codigo == 0 { return Ok(()); }
    if salida.codigo == 75 {
        anyhow::bail!("cm-heavy no arranca en {}: {} (ver §12 de AGENTS.md)", ctx.ajustes.host,
            if salida.stderr.trim().is_empty() { "sin motivo" } else { salida.stderr.trim() });
    }
    anyhow::bail!("{etiqueta} falló en {}: {}", ctx.ajustes.host, salida.stderr.trim());
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn sg162_npm_ci_idempotente_por_lock() {
        let o = comandos::orden_npm_ci("~/taller/x", "~/taller/x/logs", "frontend", "x");
        assert!(o.contains("npm ci"), "{o}");
        assert!(o.contains("package-lock.json"), "{o}");
        assert!(o.contains(".taller-lock-sha256"), "{o}");
    }

    #[test]
    fn sg171_ya_arriba_asegura_dependencias_del_front() {
        let arranque = include_str!("arranque.rs");
        let bloque = arranque.split("fn previo_y_front").nth(1).unwrap_or("");
        assert!(bloque.contains("construir_front_publico"), "ya-arriba debe rehacer el front por construir_front_publico");
        let fuente = include_str!("preparar.rs");
        let bloque = fuente.split("pub fn construir_front_publico").nth(1).unwrap_or("");
        assert!(bloque.contains("asegurar_dependencias"), "construir_front_publico debe asegurar package-lock.json");
    }

    #[test]
    fn un_env_remoto_desconocido_no_se_copia() -> anyhow::Result<()> {
        let caja = std::env::temp_dir().join("sentinela-preparar-env");
        std::fs::create_dir_all(&caja)?;
        std::fs::write(caja.join(".env"), "PORT=1\n")?;
        let ficha: Ficha = serde_json::from_str(r#"{"id":"x","envRemoto":"parcial"}"#)?;
        assert!(leer_env(&ficha, &caja, None).is_err());
        Ok(())
    }

    #[test]
    fn las_huellas_coinciden_solo_con_todos_publicados() {
        assert!(!huellas_coinciden(&[true, true], &["a".into(), "b".into()], "b"));
        assert!(huellas_coinciden(&[true, true], &["b".into(), "b".into()], "b"));
        assert!(!huellas_coinciden(&[true, false], &["b".into(), "b".into()], "b"));
        assert!(!huellas_coinciden(&[], &[], "b"));
    }

    #[test]
    fn frio_si_falta_el_binario_publicado_aunque_el_target_sea_reciente() {
        let caliente_sin_bin = Sonda { target_frio: false, bins_existe: vec![false], ..Default::default() };
        assert!(frio_para_colab(&caliente_sin_bin));
        let caliente_con_bin = Sonda { target_frio: false, bins_existe: vec![true], ..Default::default() };
        assert!(!frio_para_colab(&caliente_con_bin));
        assert!(frio_para_colab(&Sonda { target_frio: true, ..Default::default() }));
    }

    #[test]
    fn el_candidato_colab_exige_build_unico_con_binario() {
        let uno = vec![vec!["cargo".into(), "build".into(), "--bin".into(), "api".into()]];
        assert_eq!(binario_colab_candidato(&uno, &[]).as_deref(), Some("api"));
        let sin_bin = vec![vec!["cargo".into(), "build".into()]];
        assert_eq!(binario_colab_candidato(&sin_bin, &["api".into()]).as_deref(), Some("api"));
        assert_eq!(binario_colab_candidato(&sin_bin, &[]), None);
        let dos = vec![uno[0].clone(), uno[0].clone()];
        assert_eq!(binario_colab_candidato(&dos, &[]), None);
        let npm = vec![vec!["npm".into(), "run".into(), "build".into()]];
        assert_eq!(binario_colab_candidato(&npm, &["api".into()]), None);
    }

    #[test]
    fn v160_tras_pool_no_reintenta_errores_de_codigo() {
        use crate::overflow::Clase;
        use crate::overflow::preparacion::{SalidaRun, TrasPool, tras_pool};
        let r = |rc, clase, causa: &str, detalle: Vec<&str>| SalidaRun { rc, clase, causa: causa.into(), detalle: detalle.iter().map(|s| s.to_string()).collect() };
        let codigo = r(101, Clase::Codigo(101), "error: x", vec!["error[E0308]: a", "--> src/a.rs:1"]);
        assert_eq!(tras_pool(&codigo, false), TrasPool::FalloDeCodigo { rc: 101, detalle: "error[E0308]: a\n--> src/a.rs:1".into() });
        assert_eq!(tras_pool(&r(101, Clase::Codigo(101), "error: fallo", vec![]), false), TrasPool::FalloDeCodigo { rc: 101, detalle: "error: fallo".into() });
        assert_eq!(tras_pool(&r(1, Clase::Infra, "VM caída", vec![]), false), TrasPool::CaerALa66("infra: VM caída".into()));
        assert_eq!(tras_pool(&r(75, Clase::CuotaAgotada, "ocupado", vec![]), false), TrasPool::CaerALa66("cuota agotada: ocupado".into()));
        assert_eq!(tras_pool(&r(0, Clase::Codigo(0), "ok", vec![]), true), TrasPool::Entregado);
        assert_eq!(tras_pool(&r(0, Clase::Codigo(0), "ok", vec![]), false), TrasPool::CaerALa66("sin binario publicado".into()));
    }
}