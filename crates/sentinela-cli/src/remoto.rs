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
/// Como `delegar` con techo: al vencer mata el ssh y devuelve 75 (bloqueo deliberado:
/// se reencola el mismo comando cuando el titular libere). Sin techo, delega tal cual.
fn delegar_con_techo(host: &str, orden: &str, entrada: &[u8], techo: Option<std::time::Duration>) -> i32 {
    let Some(techo) = techo else { return delegar(host, orden, entrada) };
    let mut hijo = match std::process::Command::new(sentinela_base::ssh::cliente())
        .args(["-o", "BatchMode=yes", "-o", "ConnectTimeout=10", "-o", "ServerAliveInterval=30", host, orden])
        .stdin(std::process::Stdio::piped())
        .spawn()
    {
        Ok(h) => h,
        Err(e) => { eprintln!("sentinela: no se pudo abrir ssh: {e}"); return 2; }
    };
    if let Some(mut destino) = hijo.stdin.take() { let _ = destino.write_all(entrada); } // si ssh cerro la entrada, el bucle de abajo recoge su salida
    let inicio = std::time::Instant::now();
    loop {
        match hijo.try_wait() {
            Ok(Some(s)) => return if s.success() { 0 } else { codigo_de_salida(s.code()) },
            Ok(None) => {
                // Al vencer el techo se mata: el wait solo recoge el estado de salida.
                if inicio.elapsed() >= techo { let _ = hijo.kill(); let _ = hijo.wait(); return 75; }
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
            Err(e) => { eprintln!("sentinela: ssh terminó mal: {e}"); return 2; }
        }
    }
}

pub fn delegar(host: &str, orden: &str, entrada: &[u8]) -> i32 {
    let mut hijo = match std::process::Command::new(sentinela_base::ssh::cliente())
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

/// Orden remota que copia un fichero recibido por stdin y devuelve su sha256 al final.
/// Orden remota por lote (SG-69 REV-23): un solo ssh lee todos los ficheros de stdin,
/// `head -c <tam>` por fichero, verifica su sha256 y los mueve en atómico.
/// `archivos`: `(destino, tamano, sha256)` en el orden en que van los bytes en stdin.
fn orden_docs_sync_lote(archivos: &[(String, u64, String)]) -> String {
    let mut orden = String::from("leer() { dest=\"$1\"; tam=\"$2\"; sha=\"$3\"; dir=$(dirname \"$dest\"); mkdir -p \"$dir\"; tmp=\"$dest.tmp-sync\"; head -c \"$tam\" > \"$tmp\"; test \"$(sha256sum \"$tmp\" | cut -d' ' -f1)\" = \"$sha\" || { echo \"docs-sync: sha distinto en $dest\" >&2; exit 1; }; mv \"$tmp\" \"$dest\"; echo \"OK $dest $sha\"; }; ");
    for (destino, tamano, sha) in archivos {
        orden.push_str(&format!("leer \"{destino}\" {tamano} \"{sha}\"; "));
    }
    orden
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::Digest as _;
    sha2::Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// Como `delegar` pero capturando la salida (para comprobar el sha256 que devuelve el taller).
fn delegar_captura(host: &str, orden: &str, entrada: &[u8]) -> Option<std::process::Output> {
    let mut hijo = std::process::Command::new(sentinela_base::ssh::cliente())
        .args(["-o", "BatchMode=yes", "-o", "ConnectTimeout=10", "-o", "ServerAliveInterval=30", host, orden])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn().ok()?;
    if let Some(mut destino) = hijo.stdin.take() { let _ = destino.write_all(entrada); } // si ssh cerro la entrada, wait_with_output recoge el resto
    hijo.wait_with_output().ok()
}

/// Copia los protocolos del área y las skills a la 66 por el canal stdin de siempre (nada de
/// `scp` suelto), verificando el sha256 que devuelve el taller (SG-55, SG-62).
pub fn docs_sync(host: &str, area: &std::path::Path, casa: &std::path::Path) -> i32 {
    let area = area.canonicalize().unwrap_or_else(|_| area.to_path_buf());
    let mut fallos = 0;
    let mut lote: Vec<(String, u64, String)> = Vec::new();
    let mut entradas: Vec<u8> = Vec::new();
    for (local, dest) in crate::remoto_docs::archivos_docs_sync(&area, casa) {
        if !local.is_file() { continue; }
        let bytes = match std::fs::read(&local) {
            Ok(b) => b,
            Err(e) => { eprintln!("sentinela: no leo {}: {e}", local.display()); fallos += 1; continue; }
        };
        lote.push((dest.clone(), bytes.len() as u64, sha256_hex(&bytes)));
        entradas.extend_from_slice(&bytes);
    }
    if lote.is_empty() { return if fallos > 0 { 1 } else { 0 }; }
    let salida = delegar_captura(host, &orden_docs_sync_lote(&lote), &entradas);
    let texto = salida.as_ref().filter(|s| s.status.success()).map(|s| String::from_utf8_lossy(&s.stdout).into_owned()).unwrap_or_default();
    for (dest, tamano, sha) in &lote {
        if texto.contains(sha) { println!("OK {dest} ({tamano} B, sha256 verificado)"); }
        else { eprintln!("sentinela: docs-sync no pudo copiar {dest} (sha devuelto distinto o ssh falló)"); fallos += 1; }
    }
    if fallos > 0 { eprintln!("sentinela: docs-sync con {fallos} fallos"); 1 } else { 0 }
}

/// Primer campo de un `.sha256` (`sha256sum` escribe `<hex>  <nombre>`).
fn sha_de_fichero_sha256(texto: &str) -> Option<String> {
    texto.split_whitespace().next().map(str::to_owned)
}

/// SG-61: instala también el `.exe` del portátil desde el mismo run de `build-exe.yml` en
/// `%USERPROFILE%\bin\sentinela.exe`, con sha256 verificado y `.prev` (Windows permite renombrar
/// el `.exe` en uso aunque no sobrescribirlo). En Linux no hace nada.
fn instalar_exe_portatil(run_id: &str) -> bool {
    if !cfg!(windows) { return true; }
    let Some(casa) = std::env::var_os("USERPROFILE") else { return false };
    let destino = std::path::PathBuf::from(casa).join("bin").join("sentinela.exe");
    let base = sentinela_base::config::dir_temporal_local();
    let base = base.canonicalize().unwrap_or(base);
    let dir = base.join(format!("sentinela-exe-{run_id}"));
    let _ = std::fs::remove_dir_all(&dir); // limpieza del temporal: si no existe, mejor
    if std::fs::create_dir_all(&dir).is_err() { return false; }
    let descarga = std::process::Command::new("gh")
        .args(["run", "download", run_id, "-R", sentinela_base::config::repo_gh().as_str(), "-n", "sentinela-exe-windows", "-D", &dir.to_string_lossy()])
        .status();
    if !descarga.is_ok_and(|s| s.success()) {
        let _ = std::fs::remove_dir_all(&dir); // limpieza del temporal: si no existe, mejor
        eprintln!("sentinela: no se pudo descargar el .exe del portátil del run {run_id}");
        return false;
    }
    let exe = dir.join("sentinela.exe");
    let sha = std::fs::read_to_string(dir.join("sentinela.exe.sha256")).ok().and_then(|t| sha_de_fichero_sha256(&t));
    let Some(sha) = sha else {
        let _ = std::fs::remove_dir_all(&dir); // limpieza del temporal: si no existe, mejor
        eprintln!("sentinela: falta sentinela.exe.sha256 en el artefacto del run {run_id}");
        return false;
    };
    let res = sentinela_taller::instalacion::instalar(&exe, &destino, |p| {
        sentinela_base::sha256::sha256_local(p).ok().is_some_and(|h| h == sha)
    });
    let _ = std::fs::remove_dir_all(&dir); // limpieza del temporal: si no existe, mejor
    match res {
        Ok(r) => { println!("OK exe del portátil: {} (sha256 verificado, .prev guardado)", r.destino.display()); true }
        Err(e) => { eprintln!("sentinela: no se instaló el .exe del portátil: {e}"); false }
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
/// ¿El artefacto en verde corresponde a este árbol? Exige HEAD igual y árbol limpio (SG-55):
/// sin esto, un commit recién hecho instalaría en silencio el binario del run anterior.
fn artefacto_vigente(head_local: &str, head_run: &str, limpio: bool) -> bool {
    limpio && !head_local.is_empty() && head_local == head_run
}

/// Extrae `(databaseId, headSha)` del JSON de `gh run list`: el id son los dígitos tras
/// `"databaseId"` y el sha, la primera racha de 40 hex del texto.
fn parsear_run_saliente(texto: &str) -> (String, String) {
    let id = texto.split("\"databaseId\"").nth(1)
        .and_then(|r| r.split(|c: char| !c.is_ascii_digit()).find(|s| !s.is_empty()))
        .unwrap_or("").to_owned();
    let mut run = String::new();
    let mut head = String::new();
    for c in texto.chars() {
        if c.is_ascii_hexdigit() { run.push(c); } else { if run.len() == 40 { head = run.clone(); break; } run.clear(); }
    }
    if head.is_empty() && run.len() == 40 { head = run; }
    (id, head)
}

/// Rutas que cuentan como código para `self-install` (SG-84): `scripts/` va incluido
/// porque `colab-dev66.sh` y el plugin de OpenCode se embeben con `include_str!` en el binario.
const PATHS_CODIGO: &[&str] = &["crates/", "scripts/", "Cargo.toml", "Cargo.lock"];

/// Último commit que tocó código (SG-64) hasta `sha`: dos HEAD que solo difieren en
/// commits de docs comparten código y el mismo artefacto les sirve.
fn commit_de_codigo(sha: &str) -> Option<String> {
    let mut args = vec!["log", "-1", "--format=%H", sha, "--"]; args.extend(PATHS_CODIGO); git_salida(&args)
}

fn mismo_codigo(a: Option<&str>, b: Option<&str>) -> bool {
    a.is_some() && a == b
}

fn git_salida(args: &[&str]) -> Option<String> {
    let salida = std::process::Command::new("git").args(args).output().ok()?;
    if !salida.status.success() { return None; }
    Some(String::from_utf8_lossy(&salida.stdout).trim().to_owned())
}

/// Binario Linux del último `build-exe.yml` en verde en `main` cuyo headSha es este HEAD,
/// vía `gh` (SG-25). `None` si `gh` no está, no coincide el commit, el árbol está sucio o la
/// descarga falla: se compila en el taller.
/// Último run en verde de `build-exe.yml` en `main`: `(databaseId, headSha)`. `None` sin `gh`.
fn ultimo_run_verde() -> Option<(String, String)> {
    let salida = std::process::Command::new("gh")
        .args(["run", "list", "-R", sentinela_base::config::repo_gh().as_str(), "--workflow", "build-exe.yml", "--branch", "main", "--status", "success", "--limit", "1", "--json", "databaseId,headSha"])
        .output().ok()?;
    if !salida.status.success() { return None; }
    Some(parsear_run_saliente(&String::from_utf8_lossy(&salida.stdout)))
}

/// Dispara `build-exe.yml` en `main` (Sengi Basic 8) para este HEAD ya pusheado (SG-84).
/// SG-94: estado del run mas reciente de un HEAD en build-exe.yml.
#[derive(Debug, Clone, PartialEq)]
enum EstadoRun { Verde(String), Fallido(String, String), EnCurso, SinRuns }

fn ultimo_run_de_head(sha: &str) -> EstadoRun {
    let salida = std::process::Command::new("gh")
        .args(["run", "list", "-R", sentinela_base::config::repo_gh().as_str(), "--workflow", "build-exe.yml", "--branch", "main", "--limit", "5", "--json", "databaseId,headSha,status,conclusion"])
        .output();
    let texto = salida.ok().filter(|s| s.status.success()).map(|s| String::from_utf8_lossy(&s.stdout).into_owned());
    texto.as_deref().map(|t| parsear_estado_run(t, sha)).unwrap_or(EstadoRun::SinRuns)
}

fn parsear_estado_run(texto: &str, sha: &str) -> EstadoRun {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(texto) else { return EstadoRun::SinRuns };
    let Some(arr) = v.as_array() else { return EstadoRun::SinRuns };
    for run in arr {
        if run.get("headSha").and_then(|x| x.as_str()) != Some(sha) { continue; }
        let id = run.get("databaseId").and_then(|x| x.as_i64()).map(|n| n.to_string()).unwrap_or_default();
        let status = run.get("status").and_then(|x| x.as_str()).unwrap_or("");
        let conclusion = run.get("conclusion").and_then(|x| x.as_str()).unwrap_or("");
        if status != "completed" { return EstadoRun::EnCurso; }
        if conclusion == "success" { return EstadoRun::Verde(id); }
        return EstadoRun::Fallido(id, conclusion.to_owned());
    }
    EstadoRun::SinRuns
}

/// SG-94: sondea el verde del workflow; sale pronto si el run de este HEAD terminó en fallo.
fn sondear_hasta_verde(head_local: &str, es_vigente: &impl Fn(&str) -> bool) -> Option<(String, String)> {
    let mut par: Option<(String, String)> = None;
    for _ in 0..30 {
        std::thread::sleep(std::time::Duration::from_secs(10));
        if let EstadoRun::Fallido(run_id, conclusion) = ultimo_run_de_head(head_local) {
            eprintln!("sentinela: el run {run_id} de este HEAD terminó '{conclusion}'; dejo de sondear y compilo en el taller");
            return par;
        }
        let Some(p) = ultimo_run_verde() else { continue };
        par = Some(p);
        if let Some((id, head)) = &par { if !id.is_empty() && es_vigente(head) { break; } }
    }
    par
}

fn disparar_workflow() -> bool {
    let salida = std::process::Command::new("gh")
        .args(["workflow", "run", "build-exe.yml", "-R", sentinela_base::config::repo_gh().as_str(), "--ref", "main"])
        .status();
    salida.is_ok_and(|s| s.success())
}

fn artefacto_linux_reciente() -> Option<(Vec<u8>, String, String)> {
    let head_local = git_salida(&["rev-parse", "HEAD"])?;
    let limpio = git_salida(&["status", "--porcelain"]).is_some_and(|s| s.is_empty());
    let es_vigente = |head_run: &str| {
        artefacto_vigente(&head_local, head_run, limpio)
            || (limpio && mismo_codigo(commit_de_codigo(&head_local).as_deref(), commit_de_codigo(head_run).as_deref()))
    };
    let mut par = ultimo_run_verde()?;
    let (mut id, mut head_run) = (par.0.clone(), par.1.clone());
    // SG-84: sin run verde de este árbol (y árbol limpio), se dispara `build-exe.yml` en Sengi
    // (~64 s) y se espera su verde, en vez de compilar 5-22 min en la 66 bajo cm-heavy.
    if (id.is_empty() || !es_vigente(&head_run)) && limpio {
        // SG-94: no disparar si este arbol no es el del remoto: el workflow correria el codigo
        // viejo y el verde buscado nunca llegaria (600 s de sondeo + build en la 66).
        let head_remoto = git_salida(&["rev-parse", "origin/main"]);
        let despachable = head_remoto.as_deref().is_some_and(|h| h == head_local || mismo_codigo(commit_de_codigo(&head_local).as_deref(), commit_de_codigo(h).as_deref()));
        if !despachable {
            eprintln!("sentinela: HEAD {} no coincide con origin/main ({}); no disparo el workflow, compilo en el taller", head_local.get(..7).unwrap_or(&head_local), head_remoto.as_deref().and_then(|h| h.get(..7)).unwrap_or("sin-origin"));
        } else if !disparar_workflow() {
            eprintln!("sentinela: sin workflow verde de este árbol; gh no pudo dispararlo, compilo en el taller sin sondear");
        } else {
            eprintln!("sentinela: sin workflow verde de este árbol; disparo build-exe.yml en Sengi en vez de compilar en la 66");
            if let Some(p) = sondear_hasta_verde(&head_local, &es_vigente) { par = p; id.clone_from(&par.0); head_run.clone_from(&par.1); }
        }
    }
    let vigente = es_vigente(&head_run);
    if id.is_empty() || !vigente {
        eprintln!("sentinela: el último workflow verde no es este árbol (HEAD {}; {}); compilo en el taller", head_local.get(..7).unwrap_or(&head_local), if limpio { "commit distinto" } else { "árbol sucio" });
        return None;
    }
    let base_tmp = sentinela_base::config::dir_temporal_local();
    let base = base_tmp.canonicalize().unwrap_or_else(|_| base_tmp.to_path_buf());
    let dir = base.join(format!("sentinela-self-{id}"));
    let _ = std::fs::remove_dir_all(&dir); // limpieza del temporal: si no existe, mejor
    std::fs::create_dir_all(&dir).ok()?;
    let descarga = std::process::Command::new("gh")
        .args(["run", "download", &id, "-R", sentinela_base::config::repo_gh().as_str(), "-n", "sentinela-linux", "-D", &dir.to_string_lossy()])
        .status().ok()?;
    if !descarga.success() { let _ = std::fs::remove_dir_all(&dir); return None; } // temporal sin artefacto: se limpia y se rinde // temporal sin artefacto: se limpia y se rinde
    let bytes = std::fs::read(dir.join("sentinela-linux")).ok()?;
    let sha_txt = std::fs::read_to_string(dir.join("sentinela-linux.sha256")).ok()?;
    let sha = sha_txt.split_whitespace().next()?.to_owned();
    let _ = std::fs::remove_dir_all(&dir); // limpieza del temporal: si no existe, mejor
    Some((bytes, sha, id))
}

fn registrar_self_install(origen: &str, duracion_s: u64, bytes: u64, ok: bool) {
    println!("[sentinela -> {origen} | self-install | {duracion_s}s]");
    sentinela_taller::uso::registrar_motor(origen, "sentinela", "self-install", if ok { "ok" } else { "fallo" }, duracion_s, 0, bytes, 0.0);
}

/// SG-217: `self-install` solo cambiaba el `.exe`: las piezas que instala el binario (hooks
/// globales de git, plugin de OpenCode y hooks de Claude/Codex/Antigravity) llevan su plantilla
/// embebida y se quedaban con la de un binario anterior. Se refrescan las que ya existían
/// ejecutando el binario nuevo; las que el usuario no tenía no se instalan.
fn refrescar_pegamento() {
    let Some(casa) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) else { return };
    let exe = std::path::PathBuf::from(casa).join("bin").join("sentinela.exe");
    if !exe.is_file() { return; }
    for pieza in sentinela_base::guardia::revisar_guardianes() {
        if pieza.estado == sentinela_base::guardia::EstadoGuardian::NoInstalada { continue; }
        let args: Vec<&str> = pieza.comando.split_whitespace().collect();
        match std::process::Command::new(&exe).args(&args).output() {
            Ok(s) if s.status.success() => println!("OK pegamento: {} ({})", pieza.nombre, pieza.comando),
            Ok(s) => eprintln!("sentinela: no se pudo refrescar {} (código {:?})", pieza.nombre, s.status.code()),
            Err(e) => eprintln!("sentinela: no se pudo ejecutar {} para {}: {e}", exe.display(), pieza.nombre),
        }
    }
}

/// V190: `doctor` cachea `guardianes` (V195: 10 min); si esa foto sobrevive al refresco de piezas, el
/// primer `doctor` tras instalar diría «desactualizadas» aunque acaben de quedar al día.
fn invalidar_cache_doctor() {
    let ruta = sentinela_taller::estado::dir_estado().join("doctor-guardianes.json");
    // Caché derivada: si no existe o no se puede borrar, el siguiente `doctor` la recalcula.
    let _ = std::fs::remove_file(&ruta);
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
    // SG-64: árbol sucio se rechaza en 0 s. Compilar el trabajo a medias de otra sesión
    // (o instalar un binario sin commit) es justo lo que el blindaje evita.
    if git_salida(&["status", "--porcelain"]).is_some_and(|s| !s.is_empty()) {
        eprintln!("sentinela: árbol sucio: commitea o descarta antes de self-install (nada compilado)");
        return 2;
    }
    // `bash -lc` no es adorno: por ssh no interactivo el PATH no trae `~/.cargo/bin`, y `cm-heavy`
    // no encuentra `cargo`. La sesión de login sí carga el PATH del taller.
    let inicio = std::time::Instant::now();
    if let Some((bytes, sha, run_id)) = artefacto_linux_reciente() {
        eprintln!("[sentinela -> github-actions-{run_id} | self-install] artefacto descargado, instalando...");
        let orden = orden_instalar_artefacto(&sha);
        let codigo = delegar(host, &orden, &bytes);
        registrar_self_install(&format!("github-actions-{run_id}"), inicio.elapsed().as_secs(), bytes.len() as u64, codigo == 0);
        if codigo == 0 {
            // SG-61: el mismo run trae el `.exe` de Windows; se instala aquí para que nadie copie
            // a mano un binario en uso.
            if !instalar_exe_portatil(&run_id) { return 1; }
            // SG-217: el binario nuevo refresca las piezas de la guardia que ya existían.
            refrescar_pegamento();
            invalidar_cache_doctor();
            return 0;
        }
        eprintln!("sentinela: el artefacto de GitHub no instaló (código {codigo}); compilo en el taller");
    }
    eprintln!("[sentinela -> 66 | self-install] compilando con cm-heavy...");
    let compilar = sentinela_base::cita::cita(
        "cargo build --release --target-dir /var/tmp/glory-target/sentinela_self",
    );
    // El binario nuevo se prueba ANTES de pisar el que corre; si no arranca, no se toca nada.
    // La cadena va toda con `&&` (un `;` después del `if` hacía el `mv` aunque el build fallara) y
    // el log del build se imprime si algo se rompe.
    let log_self = sentinela_base::config::texto_taller("log_self").unwrap_or_else(|| "/tmp/sentinela-self.log".to_owned());
    let orden = format!(
        "set -e; cd {} && \
         if ! cm-heavy bash -lc {} >{log_self} 2>&1; then echo 'sentinela: falló el build'; tail -5 {log_self}; exit 1; fi && \
         install -m 755 /var/tmp/glory-target/sentinela_self/release/sentinela $HOME/.local/bin/sentinela.new && \
         $HOME/.local/bin/sentinela.new --version >/dev/null && \
         $HOME/.local/bin/sentinela.new explicar archivo-enorme >/dev/null && \
         ( if test -f $HOME/.local/bin/sentinela; then cp -a $HOME/.local/bin/sentinela $HOME/.local/bin/sentinela.prev; fi ) && \
         mv $HOME/.local/bin/sentinela.new $HOME/.local/bin/sentinela && \
         $HOME/.local/bin/sentinela --version",
        ruta_remota_citada(dir),
        compilar,
    );
    // SG-64: si cm-heavy está ocupado, su titular se ve al instante y la espera tiene
    // techo (SENTINELA_ESPERA_CM_HEAVY_S, 120 s): al vencer, 75 deliberado para reencolar
    // el mismo comando, en vez de minutos mudos en cola.
    let titular = delegar_captura(host, "cat ~/.local/share/cm-heavy/cm-heavy.lock.owner 2>/dev/null || true", b"")
        .map(|s| String::from_utf8_lossy(&s.stdout).trim().to_owned())
        .unwrap_or_default();
    let ocupado = titular.contains("pid=");
    let ventana_s: u64 = std::env::var("SENTINELA_ESPERA_CM_HEAVY_S").ok().and_then(|v| v.parse().ok()).unwrap_or(120);
    if ocupado {
        eprintln!("[self-install] cm-heavy ocupado ({titular}); espero hasta {ventana_s}s y si no libera, salgo con 75 para reencolar");
    }
    let techo = if ocupado { Some(std::time::Duration::from_secs(ventana_s)) } else { None };
    let codigo = delegar_con_techo(host, &orden, b"", techo);
    if codigo == 75 && ocupado {
        eprintln!("sentinela: cm-heavy sigue ocupado tras {ventana_s}s ({titular}); reencola el mismo self-install cuando libere");
    }
    registrar_self_install("66", inicio.elapsed().as_secs(), 0, codigo == 0);
    if codigo != 0 { eprintln!("sentinela: la instalación en {host} falló (código {codigo})"); }
    codigo
}

/// Cita una ruta del taller dejando que `$HOME` lo expanda el shell remoto.
///
/// [por que] `~/taller/x` entre comillas es un directorio llamado `~`: el shell no toca la tilde
/// dentro de comillas. `"$HOME"/'taller/x'` sí se expande y aguanta espacios en el id.
fn ruta_remota_citada(dir: &str) -> String {
    match dir.strip_prefix("~/") {
        Some(resto) => format!("\"$HOME\"/{}", sentinela_base::cita::cita(resto)),
        None => sentinela_base::cita::cita(dir),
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
    fn sg84_scripts_cuenta_como_codigo() {
        assert!(super::PATHS_CODIGO.contains(&"scripts/"), "colab-dev66.sh se embebe con include_str!: debe invalidar el artefacto");
        assert!(super::PATHS_CODIGO.contains(&"crates/"));
    }

    #[test]
    fn mismo_codigo_acepta_solo_docs_intermedios() {
        assert!(super::mismo_codigo(Some("abc"), Some("abc")));
        assert!(!super::mismo_codigo(Some("abc"), Some("abd")));
        assert!(!super::mismo_codigo(None, None));
        assert!(!super::mismo_codigo(Some("abc"), None));
    }

    #[test]
    fn artefacto_solo_si_head_coincide_y_arbol_limpio() {
        assert!(super::artefacto_vigente("abc", "abc", true));
        assert!(!super::artefacto_vigente("abc", "abd", true));
        assert!(!super::artefacto_vigente("abc", "abc", false));
        assert!(!super::artefacto_vigente("", "", true));
        let (id, head) = super::parsear_run_saliente("[{\"databaseId\":51257284761,\"headSha\":\"0123456789abcdef0123456789abcdef01234567\"}]");
        assert_eq!(id, "51257284761");
        assert_eq!(head, "0123456789abcdef0123456789abcdef01234567");
    }

    #[test]
    fn la_orden_de_artefacto_verifica_sha_y_deja_prev() {
        let orden = super::orden_instalar_artefacto("abc123");
        assert!(orden.contains("sha256sum -c"), "{orden}");
        assert!(orden.contains("abc123"), "{orden}");
        assert!(orden.contains("sentinela.prev"), "{orden}");
        assert!(orden.contains("cat > $HOME/.local/bin/sentinela.new"), "{orden}");
    }

    #[test]
    fn sha_de_fichero_sha256_toma_el_primer_campo() {
        assert_eq!(super::sha_de_fichero_sha256("abc123  sentinela.exe\n").as_deref(), Some("abc123"));
        assert_eq!(super::sha_de_fichero_sha256("  \n"), None);
    }

    #[test]
    fn sg94_parsea_estado_del_run_por_head() {
        use super::{parsear_estado_run, EstadoRun};
        let sha = "abc123abc123abc123abc123abc123abc123abcd";
        let mk = |id: i64, head: &str, status: &str, conc: Option<&str>| serde_json::json!([{ "databaseId": id, "headSha": head, "status": status, "conclusion": conc }]).to_string();
        assert_eq!(parsear_estado_run(&mk(51400000001, sha, "completed", Some("success")), sha), EstadoRun::Verde("51400000001".into()));
        assert_eq!(parsear_estado_run(&mk(51400000002, sha, "completed", Some("failure")), sha), EstadoRun::Fallido("51400000002".into(), "failure".into()));
        assert_eq!(parsear_estado_run(&mk(3, sha, "in_progress", None), sha), EstadoRun::EnCurso);
        assert_eq!(parsear_estado_run(&mk(4, "otrosha", "completed", Some("success")), sha), EstadoRun::SinRuns);
        assert_eq!(parsear_estado_run("basura", sha), EstadoRun::SinRuns);
        assert_eq!(parsear_estado_run("[]", sha), EstadoRun::SinRuns);
    }


    #[test]
    fn sg69_docs_sync_lote_en_un_solo_ssh() {
        let orden = super::orden_docs_sync_lote(&[
            ("$HOME/taller/AGENTS.md".to_owned(), 42, "abc".to_owned()),
            ("$HOME/.agents/skills/sentinela/SKILL.md".to_owned(), 7, "def".to_owned()),
        ]);
        assert!(orden.contains("head -c \"$tam\""), "{orden}");
        assert!(orden.contains("leer \"$HOME/taller/AGENTS.md\" 42 \"abc\""), "{orden}");
        assert!(orden.contains("leer \"$HOME/.agents/skills/sentinela/SKILL.md\" 7 \"def\""), "{orden}");
        assert_eq!(super::orden_docs_sync_lote(&[]).matches("leer \"").count(), 0, "sin ficheros: ninguna llamada");
        assert_eq!(super::sha256_hex(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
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
