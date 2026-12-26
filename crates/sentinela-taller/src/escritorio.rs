/*! `sentinela app <id>`: el `.exe` de Windows de una app de escritorio, compilado en el taller.

[por que el front se compila primero, en el taller] Tauri empotra el front compilado dentro del `.exe`,
y `dist/` no viaja por Mutagen (está en `sync.ignorar`): en el taller solo existe si se construye allí.
Un `.exe` armado con un `dist` viejo se ve igual de bien y sirve la versión anterior.

[por que el paquete se saca de `src-tauri/Cargo.toml`] En un workspace, `cargo build` sin `-p`
compila el paquete raíz, que puede ser una lib vacía: sale código 0 y ningún `.exe`. El de la
ventana es siempre el de `src-tauri/`, y si el escritorio vive en un subdirectorio hay que decirle a
`cargo` dónde está su manifiesto (`--manifest-path`) porque la raíz del proyecto no es el paquete.

[por que el temporal vive en `~/.local/share`] `cm-sweep` barre `/var/tmp` y `~/.cache` sin umbral:
un artefacto que hay que recuperar después no puede vivir donde lo borra el barrido. El target de
compilación se queda en `/var/tmp` a propósito: es caché podable y si se lo lleva, solo toca
recompilar.

[por que se compara el hash al instalar] Un `.exe` de Tauri no contesta `--version` (abre la
ventana); la prueba de que lo instalado es lo compilado es el sha256 del archivo, no lanzar en el
portátil una app que se quedaría esperando a que la cierren. */

use std::path::{Path, PathBuf};

use crate::cita::{cita, unir};
use crate::contexto::Contexto;
use crate::ficha::{AppEscritorio, Ficha};
use crate::rutas::Rutas;
use crate::{instalacion, transporte};

use crate::ciclo::{preparar, validar, Informe};

/// Triple del build cruzado: sin `--target` `cargo xwin` compila para Linux en silencio.
use crate::comandos::TARGET_WINDOWS;

/// Caché del SDK de cargo-xwin, fuera de `~/.cache` (que `cm-sweep` barre a los 7 días).
///
/// [por que `~` y no `$HOME`] La orden interna viaja entre comillas simples: un `$HOME` llegaría
/// literal al taller. En una asignación bash la tilde sí expande.
use crate::comandos::XWIN_CACHE;

/// `sentinela app <id>`.
pub fn ejecutar(ctx: &Contexto, id: &str) -> Informe {
    let inicio = std::time::Instant::now();
    let informe = match intentar(ctx, id) {
        Ok(resumen) => Informe::ok(resumen),
        Err(e) => Informe::mal(format!("app {id}: {e}")),
    };
    // SG-85: la ruta 66 de `app` también deja fila en motores.log (uso --motores la ve).
    let res = if informe.codigo == 0 { "ok" } else { "error" };
    crate::uso::registrar_motor("66", id, "app", res, inicio.elapsed().as_secs(), 0, 0, 0.0);
    informe
}

fn intentar(ctx: &Contexto, id: &str) -> anyhow::Result<String> {
    let ficha = ctx.ficha(id)?;
    validar(ctx, ficha)?;
    let app = ficha.app_escritorio.as_ref()
        .ok_or_else(|| anyhow::anyhow!("la ficha no declara appEscritorio: no es una app de escritorio"))?;
    let instalado = instalado_de(app)?;
    let raiz = ctx.raiz(ficha);
    let src_tauri = crate::ruta::dentro(&raiz, relativa(app.src_tauri.as_deref(), "src-tauri"));
    if !src_tauri.is_dir() {
        anyhow::bail!("no existe {} (no es una app de escritorio)", src_tauri.display());
    }
    let front_rel = relativa(app.front.as_deref(), ".");
    let front = crate::ruta::dentro(&raiz, front_rel);
    let rutas = ctx.rutas(ficha, &ctx.rama(ficha));

    let mutagen = ctx.taller.mutagen.clone()
        .ok_or_else(|| anyhow::anyhow!("config.toml no declara [sync] binario (Mutagen)"))?;
    // Sin la réplica al día, el front y el `.exe` se construyen sobre un árbol viejo.
    crate::mutagen::asegurar(&mutagen, &ficha.id, &raiz, &ctx.taller.ignores_sync(&ficha.id), &ctx.ajustes)?;

    let mut notas = vec![format!("rama {}", ctx.rama(ficha))];
    if front.join("package.json").is_file() {
        construir_front(ctx, ficha, &src_tauri, front_rel, &front, &rutas, &raiz, id)?;
        notas.push("front compilado en el taller".to_owned());
    } else {
        // Una app que empotra el `dist` de otro proyecto no construye front propio.
        notas.push("sin front propio: empotra el artefacto de su proyecto consumido".to_owned());
    }

    let exe = compilar_exe(ctx, &raiz, &src_tauri, &rutas, id)?;
    let copia = traer(ctx, id, &exe)?;
    instalar(&copia, &instalado, &exe, ctx)?;
    notas.push(format!("instalado en {}", instalado.display()));
    Ok(format!("app {id}: listo ({})", notas.join("; ")))
}

/// Campo de la ficha con su valor por defecto; vacío o solo espacios cuenta como ausente.
fn relativa<'a>(valor: Option<&'a str>, por_defecto: &'a str) -> &'a str {
    valor.map(str::trim).filter(|s| !s.is_empty()).unwrap_or(por_defecto)
}

/// Ruta donde la ficha espera el `.exe` en el portátil.
fn instalado_de(app: &AppEscritorio) -> anyhow::Result<PathBuf> {
    let ruta = relativa(app.instalado.as_deref(), "");
    if ruta.is_empty() { anyhow::bail!("appEscritorio.instalado vacío: no sé dónde instalarlo"); }
    Ok(PathBuf::from(ruta))
}

/// Pasos del front de una app: los `construirFront` de la ficha si los declara; si no, `npm run build` (SG-68 REV-05).
fn pasos_front(build: Option<&crate::ficha::BloqueBuild>) -> Vec<Vec<String>> {
    if let Some(b) = build { if !b.construir_front.is_empty() { return b.construir_front.clone(); } }
    vec![vec!["npm".to_owned(), "run".to_owned(), "build".to_owned()]]
}

/// Construye el front en el taller y comprueba que dejó lo que `tauri.conf.json` empotra.
#[allow(clippy::too_many_arguments)]
fn construir_front(
    ctx: &Contexto, ficha: &Ficha, src_tauri: &Path, front_rel: &str, front: &Path, rutas: &Rutas, raiz: &Path, id: &str,
) -> anyhow::Result<()> {
    let dir_front = en_remoto(&rutas.dir_remoto, front_rel);
    // `node_modules` no viaja por Mutagen: sin `npm ci` en el taller, `vite build` falla con
    // `vite: not found` en un front que en el portátil compila. Idempotente por el sha256 del lock.
    if front.join("package-lock.json").is_file() {
        let orden = crate::comandos::orden_npm_ci(&rutas.dir_remoto, &rutas.dir_logs, front_rel, id);
        preparar::correr_largo(ctx, &orden, &format!("npm ci ({front_rel})"))?;
    }
    for (i, paso) in pasos_front(ficha.build.as_ref()).iter().enumerate() {
        let orden = crate::comandos::orden_construir_front(&dir_front, &rutas.dir_logs, id, paso, &format!("front-{i}"));
        preparar::correr_largo(ctx, &orden, "el front")?;
    }

    // [por que se lee `frontendDist` y no `dist`] Es la fuente de lo que se empotra: hay apps que
    // apuntan a un `ui/` estático y otras al `dist` de OTRO proyecto. Exigir `dist/index.html`
    // daba por roto un front que estaba bien; y si apunta fuera del proyecto, ese artefacto lo
    // construye su dueño (lo vigila `sentinela artefactos`).
    let conf = std::fs::read_to_string(src_tauri.join("tauri.conf.json")).unwrap_or_default();
    let Some(empotrado) = frontend_dist(&conf, src_tauri, raiz, &rutas.dir_remoto) else {
        return Ok(());
    };
    if !transporte::existe(&ctx.ajustes, &format!("{empotrado}/index.html"))? {
        anyhow::bail!("el front no dejó {empotrado}/index.html en {}", ctx.ajustes.host);
    }
    Ok(())
}

/// Ruta remota de lo que empotra `tauri.conf.json`; `None` si apunta fuera del proyecto.
pub fn frontend_dist(conf: &str, src_tauri: &Path, raiz: &Path, dir_remoto: &str) -> Option<String> {
    let valor: serde_json::Value = serde_json::from_str(conf).ok()?;
    let rel = valor.get("build")?.get("frontendDist")?.as_str()?;
    // sentinela-ok(path-join-sin-canonicalize): `rel` viene de `tauri.conf.json` y el resultado se recorta con `strip_prefix(raiz)` unas líneas después.
    let destino = normalizar(&src_tauri.join(rel));
    let dentro = destino.strip_prefix(raiz).ok()?;
    Some(en_remoto(dir_remoto, &en_slash(dentro)))
}

/// Compila el `.exe` con `cargo xwin` bajo el candado de carga pesada. Devuelve su ruta en el taller.
fn compilar_exe(ctx: &Contexto, raiz: &Path, src_tauri: &Path, rutas: &Rutas, id: &str) -> anyhow::Result<String> {
    let manifiesto = src_tauri.join("Cargo.toml");
    let toml = std::fs::read_to_string(&manifiesto)
        .map_err(|e| anyhow::anyhow!("no se pudo leer {}: {e}", manifiesto.display()))?;
    let paquete = crate::binario::parsear_cargo_toml(&toml).0
        .ok_or_else(|| anyhow::anyhow!("{} no tiene [package].name: no sé qué paquete compilar", manifiesto.display()))?;

    let mut argv = vec![
        "cargo".to_owned(), "xwin".to_owned(), "build".to_owned(), "--release".to_owned(),
        "--target".to_owned(), TARGET_WINDOWS.to_owned(), "-p".to_owned(), paquete.clone(),
    ];
    let estandar = normalizar(src_tauri) == normalizar(&raiz.join("src-tauri"));
    if !estandar {
        // Un `src-tauri/` en subdirectorio no es el paquete de la raíz: sin su manifiesto, cargo
        // compila el workspace y no hay `.exe`.
        let rel = src_tauri.strip_prefix(raiz).map_err(|_| anyhow::anyhow!(
            "{} queda fuera de {}", src_tauri.display(), raiz.display()))?;
        argv.push("--manifest-path".to_owned());
        argv.push(format!("{}/Cargo.toml", en_slash(rel)));
    }

    // Cargo corre en el árbol del taller; `--manifest-path` va relativo por eso mismo.
    // SG-63 Fase 4: sonda sin espera (CM_HEAVY_SIN_ESPERA=1). Si la 66 esta libre, compila aqui
    // sin esperar; si esta ocupada (76), el .exe se compila en el pool (Colab xwin) y baja a la 66,
    // dejando su fila en motores.log via el overflow. Si el pool no puede, se vuelve a la cola local.
    let montar = |sin_espera: bool| {
        let candado = if sin_espera { format!("CM_HEAVY_SIN_ESPERA=1 {}", ctx.ajustes.lock) } else { ctx.ajustes.lock.clone() };
        format!(
            "cd {} && {}{} CARGO_TARGET_DIR={} {} {}",
            cita(&rutas.dir_remoto), crate::comandos::SIN_RUSTC_WRAPPER, XWIN_CACHE,
            cita(&rutas.target), candado, unir(&argv),
        )
    };
    let log = format!("{}/exe-{}.log", rutas.dir_logs, crate::mutagen::slug(id));
    let montar_orden = |interno: &str| format!("mkdir -p {} && bash -lc {} >> {} 2>&1", cita(&rutas.dir_logs), cita(interno), cita(&log));
    let exe = format!("{}/{TARGET_WINDOWS}/release/{paquete}.exe", rutas.target.trim_end_matches('/'));
    let sonda = transporte::correr(&ctx.ajustes.host, &montar_orden(&montar(true)), &[], &ctx.ajustes)?;
    if sonda.codigo == 76 {
        eprintln!("[app {id}] cm-heavy ocupado ({}); compilo el .exe en el pool sin esperar la cola", titular_de(&sonda.stderr));
        if compilar_en_pool(ctx, id, raiz, rutas, &argv, &paquete)
            && transporte::existe(&ctx.ajustes, &exe)? {
            return Ok(exe);
        }
        eprintln!("[app {id}] pool no disponible; vuelvo a compilar en la 66 (en cola)");
        preparar::correr_largo(ctx, &montar_orden(&montar(false)), &format!("el .exe (log {log})"))?;
    } else if sonda.codigo != 0 {
        anyhow::bail!("el .exe (log {log}) falló en {}: {}", ctx.ajustes.host, salida_corta(&sonda));
    }
    if !transporte::existe(&ctx.ajustes, &exe)? {
        anyhow::bail!("el build terminó pero no dejó {exe}");
    }
    Ok(exe)
}

/// Titular de `cm-heavy` en un stderr de sonda: la línea `pid=...` si viene; si no, un resumen corto.
fn titular_de(stderr: &str) -> String {
    stderr.lines().find(|l| l.contains("pid="))
        .map_or_else(|| "sin titular visible".to_owned(), |l| l.trim().to_owned())
}

fn salida_corta(s: &transporte::Salida) -> String {
    let t = s.stderr.trim();
    if t.is_empty() { format!("codigo {}", s.codigo) } else { t.to_owned() }
}

/// SG-63 Fase 4: compila el `.exe` en el pool (Colab xwin via overflow) y lo baja a la 66.
/// Devuelve `false` ante cualquier fallo: quien llama recompila en la 66 en cola, con el front de alli.
fn compilar_en_pool(ctx: &Contexto, id: &str, raiz: &Path, rutas: &Rutas, argv: &[String], paquete: &str) -> bool {
    let args_pool: Vec<String> = argv.iter().skip(1).cloned().collect();
    let plan = crate::paquete::cargo::Plan {
        id: id.to_owned(), raiz: raiz.to_path_buf(), rutas: rutas.clone(), args: args_pool,
        env: Vec::new(), prepath: Vec::new(), nombre_bd: None, base_bd: None, semilla: None, stall_s: None,
    };
    if !matches!(crate::overflow::despachar(ctx, &plan, ""), Some(Ok(0))) { return false; }
    descargar_exe_colab(ctx, id, rutas, paquete)
}

/// Baja el `.exe` recién compilado en alguna sesión del pool a su sitio en la 66 (hecho como en
/// `preparar::descargar_binario_colab`): valida que sea un PE (`MZ`) antes del `mv` atómico.
pub(crate) fn descargar_exe_colab(ctx: &Contexto, id: &str, rutas: &Rutas, paquete: &str) -> bool {
    let destino = format!("{}/{TARGET_WINDOWS}/release/{paquete}.exe", rutas.target.trim_end_matches('/'));
    let Some((dir_destino, _)) = destino.rsplit_once('/') else { return false };
    let tmp = format!("{dir_destino}/.{paquete}.nuevo.exe");
    let seg: String = id.chars().map(|c| if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') { c } else { '-' }).collect();
    let origen = format!("/content/target/{}/{TARGET_WINDOWS}/release/{paquete}.exe", seg.replace("..", "-"));
    let mut sesiones: Vec<String> = crate::overflow::colab::sesiones_desde(&ctx.taller.overflow.trabajadores);
    if sesiones.is_empty() { sesiones = vec!["taller-cpu".to_owned(), "taller-cpu-2".to_owned()]; }
    let q = |r: &str| crate::cita::cita_remota(r).unwrap_or_else(|_| cita(r));
    for sesion in &sesiones {
        let orden = format!(
            "export PATH=\"$HOME/.local/bin:$HOME/.cargo/bin:$PATH\" PYTHON_KEYRING_BACKEND=keyrings.alt.file.PlaintextKeyring; mkdir -p {} && colab download -s {} {} {} && test -s {} && head -c 2 {} | od -An -tx1 | grep -qi '4d.*5a' && mv -f {} {}",
            q(dir_destino), cita(sesion), cita(&origen), q(&tmp), q(&tmp), q(&tmp), q(&tmp), q(&destino),
        );
        if transporte::correr(&ctx.ajustes.host, &orden, &[], &ctx.ajustes).map(|s| s.codigo == 0).unwrap_or(false) { return true; }
    }
    false
}

/// Baja el `.exe` a `~/.local/share/<id>/` del portátil, fuera de la réplica y de `cm-sweep`.
fn traer(ctx: &Contexto, id: &str, exe: &str) -> anyhow::Result<PathBuf> {
    let dir = crate::estado::dir_estado().join("artefactos");
    std::fs::create_dir_all(&dir).map_err(|e| anyhow::anyhow!("no se pudo crear {}: {e}", dir.display()))?;
    let nombre = Path::new(exe).file_name().map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| format!("{id}.exe"));
    let destino = crate::ruta::dentro(&dir, &nombre);
    transporte::traer(&ctx.ajustes, exe, &destino)?;
    Ok(destino)
}

/// Pone la copia en su sitio y comprueba que es exactamente la compilada.
fn instalar(copia: &Path, instalado: &Path, exe: &str, ctx: &Contexto) -> anyhow::Result<()> {
    // Un `.exe` de Tauri no contesta `--version`: abre la ventana y en el portátil se quedaría
    // esperando a que la cierren. La prueba de identidad es el sha256 del archivo compilado.
    let esperado = transporte::sha256_remoto(&ctx.ajustes, exe)?;
    let hash = transporte::sha256_local(copia)?;
    if hash != esperado {
        anyhow::bail!("la copia bajada no coincide con el .exe del taller ({hash} != {esperado})");
    }
    instalacion::instalar(copia, instalado, |p| transporte::sha256_local(p).ok().is_some_and(|h| h == hash))?;
    Ok(())
}

/// Une una raíz remota con una ruta relativa de Windows, siempre con `/`.
fn en_remoto(dir_remoto: &str, rel: &str) -> String {
    let rel = rel.trim();
    if rel.is_empty() || rel == "." { dir_remoto.trim_end_matches('/').to_owned() }
    else { format!("{}/{}", dir_remoto.trim_end_matches('/'), en_slash(Path::new(rel))) }
}

/// Ruta relativa con `/` (el taller no conoce `\`).
fn en_slash(ruta: &Path) -> String {
    ruta.components().map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>().join("/")
}

/// Normaliza `.`/`..` sin tocar el disco (el proyecto puede no existir en el taller al calcular).
fn normalizar(ruta: &Path) -> PathBuf {
    let mut salida = PathBuf::new();
    for c in ruta.components() {
        match c {
            std::path::Component::ParentDir => { salida.pop(); }
            std::path::Component::CurDir => {}
            otro => salida.push(otro.as_os_str()),
        }
    }
    salida
}

#[cfg(test)]
mod pruebas {

    #[test]
    fn sg68_app_usa_construir_front_de_la_ficha() {
        let con_build = crate::ficha::BloqueBuild { construir_front: vec![vec!["pnpm".to_owned(), "build".to_owned()]], ..Default::default() };
        assert_eq!(super::pasos_front(Some(&con_build)), vec![vec!["pnpm".to_owned(), "build".to_owned()]]);
        assert_eq!(super::pasos_front(None), vec![vec!["npm".to_owned(), "run".to_owned(), "build".to_owned()]]);
        assert_eq!(super::pasos_front(Some(&crate::ficha::BloqueBuild::default())), vec![vec!["npm".to_owned(), "run".to_owned(), "build".to_owned()]]);
    }
    use super::*;

    #[test]
    fn titular_sale_del_stderr_de_la_sonda() {
        assert_eq!(titular_de("en cola pid=4070105 proyecto=x\notra"), "en cola pid=4070105 proyecto=x");
        assert_eq!(titular_de("sin nada"), "sin titular visible");
    }

    #[test]
    fn el_front_empotrado_se_resuelve_contra_src_tauri() {
        let raiz = Path::new("/area/app");
        let src = raiz.join("src-tauri");
        let conf = r#"{"build":{"frontendDist":"../frontend/dist"}}"#;
        assert_eq!(frontend_dist(conf, &src, raiz, "~/taller/app").as_deref(), Some("~/taller/app/frontend/dist"));
        let dentro = r#"{"build":{"frontendDist":"ui"}}"#;
        assert_eq!(frontend_dist(dentro, &src, raiz, "~/taller/app").as_deref(), Some("~/taller/app/src-tauri/ui"));
        let raiz_misma = r#"{"build":{"frontendDist":".."}}"#;
        assert_eq!(frontend_dist(raiz_misma, &src, raiz, "~/taller/app").as_deref(), Some("~/taller/app"));
    }

    #[test]
    fn un_front_de_otro_proyecto_no_se_exige() {
        let raiz = Path::new("/area/app");
        let conf = r#"{"build":{"frontendDist":"/area/web/dist"}}"#;
        assert_eq!(frontend_dist(conf, &raiz.join("src-tauri"), raiz, "~/taller/app"), None);
        assert_eq!(frontend_dist("{ no json", &raiz.join("src-tauri"), raiz, "~/taller/app"), None);
    }

    #[test]
    fn la_ruta_remota_usa_barras_y_no_duplica_la_raiz() {
        assert_eq!(en_remoto("~/taller/x/", "."), "~/taller/x");
        assert_eq!(en_remoto("~/taller/x", "clients/desktop"), "~/taller/x/clients/desktop");
        assert_eq!(en_slash(Path::new("clients/desktop/src-tauri")), "clients/desktop/src-tauri");
    }

    #[test]
    fn normalizar_resuelve_puntos_sin_tocar_el_disco() {
        assert_eq!(normalizar(Path::new("/a/b/../c/./d")), PathBuf::from("/a/c/d"));
    }

    #[test]
    fn un_instalado_vacio_no_se_adivina() {
        let app = AppEscritorio { src_tauri: None, front: None, instalado: Some("  ".into()) };
        assert!(instalado_de(&app).is_err());
        let app = AppEscritorio { src_tauri: None, front: None, instalado: Some("C:/x/y.exe".into()) };
        assert_eq!(instalado_de(&app).ok(), Some(PathBuf::from("C:/x/y.exe")));
    }
}
