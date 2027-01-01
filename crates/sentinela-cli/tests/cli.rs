//! Contrato mínimo del binario: `--version` y `--help` responden sin config.
//!
//! [por que devuelven Result] El workspace deniega `unwrap`/`expect`/`panic!` también aquí, y
//! una prueba no necesita una excepción: con `?` un binario que no arranca falla con su error.

use std::error::Error;
use std::process::Command;

fn bin() -> Result<Command, Box<dyn Error>> {
    // [por que `option_env!`] `env!` no compila bajo `clippy --all-targets` (cargo solo define
    // CARGO_BIN_EXE_* al compilar la prueba con `cargo test`) y `expect` está denegado.
    let ruta = option_env!("CARGO_BIN_EXE_sentinela")
        .ok_or("CARGO_BIN_EXE_sentinela: lanza la prueba con `cargo test`, no con clippy")?;
    Ok(Command::new(ruta))
}

#[test]
fn version_imprime_la_del_paquete() -> Result<(), Box<dyn Error>> {
    let salida = bin()?.arg("--version").output()?;
    assert!(salida.status.success());
    let texto = String::from_utf8_lossy(&salida.stdout);
    assert!(texto.contains(env!("CARGO_PKG_VERSION")), "salida: {texto}");
    Ok(())
}

#[test]
fn help_lista_config() -> Result<(), Box<dyn Error>> {
    let salida = bin()?.arg("--help").output()?;
    assert!(salida.status.success());
    assert!(String::from_utf8_lossy(&salida.stdout).contains("config"));
    Ok(())
}

#[test]
fn publico_sin_config_no_exige_taller() -> Result<(), Box<dyn Error>> {
    let dir = std::env::temp_dir().join(format!("sentinela-publico-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("src"))?;
    std::fs::write(dir.join("Cargo.toml"), "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2021\"\n")?;
    std::fs::write(dir.join("src/main.rs"), "fn main() {}\n")?;
    let git = |args: &[&str]| -> Result<(), Box<dyn Error>> {
        let estado = Command::new("git").args(args).current_dir(&dir).status()?;
        assert!(estado.success(), "git {args:?}");
        Ok(())
    };
    git(&["init", "-q"])?;
    git(&["config", "user.email", "test@example.com"])?;
    git(&["config", "user.name", "test"])?;
    git(&["add", "Cargo.toml", "src/main.rs"])?;
    git(&["commit", "-qm", "init"])?;
    let sin_config = dir.join("no-existe.toml");
    let correr = |args: &[&str]| -> Result<std::process::Output, Box<dyn Error>> {
        let mut c = bin()?;
        c.args(args).current_dir(&dir).env("SENTINELA_CONFIG", &sin_config).env("SENTINELA_AREA", &dir);
        Ok(c.output()?)
    };
    let help = correr(&["--help"])?;
    let texto = String::from_utf8_lossy(&help.stdout).to_lowercase();
    if cfg!(feature = "taller") {
        assert!(texto.contains("kaggle"), "help taller: {texto}");
        let kaggle_help = correr(&["kaggle", "--help"])?;
        assert!(kaggle_help.status.success(), "kaggle --help: {}", String::from_utf8_lossy(&kaggle_help.stderr));
    } else {
        assert!(!texto.contains("kaggle"), "help publico: {texto}");
    }
    let hoja = correr(&["reglas", "--para-agentes"])?;
    let texto = String::from_utf8_lossy(&hoja.stdout).to_lowercase();
    if cfg!(feature = "taller") {
        assert!(texto.contains("kaggle gpu manual"), "hoja taller: {texto}");
        assert!(hoja.stdout.len() / 4 <= 3000, "hoja taller tokens aprox: {}", hoja.stdout.len() / 4);
    } else {
        assert!(!texto.contains("kaggle"), "hoja publica: {texto}");
    }
    assert!(correr(&["reglas"])?.status.success());
    assert!(correr(&["explicar", "archivo-enorme"])?.status.success());
    let check = correr(&["check"])?;
    let texto = format!("{}{}", String::from_utf8_lossy(&check.stdout), String::from_utf8_lossy(&check.stderr));
    assert_ne!(check.status.code(), Some(2), "check pidio config: {texto}");
    assert!(!texto.contains("no se pudo leer"), "check pidio config: {texto}");
    let alcance = correr(&["alcance"])?;
    let texto = String::from_utf8_lossy(&alcance.stdout);
    assert!(alcance.status.success(), "alcance: {texto}");
    assert!(texto.contains("rama"), "alcance: {texto}");
    let check_all = correr(&["check", "--all"])?;
    let texto = format!("{}{}", String::from_utf8_lossy(&check_all.stdout), String::from_utf8_lossy(&check_all.stderr));
    assert_ne!(check_all.status.code(), Some(2), "check --all pidio config: {texto}");
    assert!(texto.contains("higiene-cargo"), "check --all: {texto}");
    let problemas = correr(&["problemas"])?;
    let texto = String::from_utf8_lossy(&problemas.stdout);
    assert!(texto.contains("roadmap"), "problemas: {texto}");
    let todos = correr(&["problemas", "--todos"])?;
    let texto = format!("{}{}", String::from_utf8_lossy(&todos.stdout), String::from_utf8_lossy(&todos.stderr));
    assert!(todos.status.success(), "problemas --todos: {texto}");
    assert!(texto.contains("sin WIP"), "problemas --todos: {texto}");
    let nombre = dir.file_name().ok_or("sin nombre de carpeta")?.to_string_lossy().to_string();
    let proyecto = correr(&["problemas", "--proyecto", &nombre])?;
    let texto = format!("{}{}", String::from_utf8_lossy(&proyecto.stdout), String::from_utf8_lossy(&proyecto.stderr));
    assert!(!texto.contains("no está en [[registro.proyectos]]"), "problemas --proyecto pidio config: {texto}");
    assert_ne!(proyecto.status.code(), Some(2), "problemas --proyecto fallo: {texto}");
    if cfg!(feature = "taller") {
        let ruta_cmd = correr(&["ruta"])?;
        let texto = format!("{}{}", String::from_utf8_lossy(&ruta_cmd.stdout), String::from_utf8_lossy(&ruta_cmd.stderr));
        assert!(ruta_cmd.status.success(), "ruta: {texto}");
        assert!(texto.contains("sin config.toml"), "ruta: {texto}");
        assert!(!texto.contains("no se pudo leer"), "ruta pidio config: {texto}");
        let cola = correr(&["cola"])?;
        let texto = format!("{}{}", String::from_utf8_lossy(&cola.stdout), String::from_utf8_lossy(&cola.stderr));
        assert!(cola.status.success(), "cola: {texto}");
        assert!(!texto.contains("no se pudo leer"), "cola pidio config: {texto}");
        let doctor = correr(&["doctor"])?;
        let texto = format!("{}{}", String::from_utf8_lossy(&doctor.stdout), String::from_utf8_lossy(&doctor.stderr));
        assert_ne!(doctor.status.code(), Some(2), "doctor pidio config: {texto}");
        assert!(!texto.contains("no se pudo leer"), "doctor pidio config: {texto}");
        assert!(texto.contains("sin config.toml"), "doctor: {texto}");
        for args in [&["status"][..], &["logs", "sentinela"][..], &["app", "sentinela"][..], &["up", "sentinela", "--sin-bd"][..], &["puertos"][..]] {
            let salida = correr(args)?;
            let texto = format!("{}{}", String::from_utf8_lossy(&salida.stdout), String::from_utf8_lossy(&salida.stderr));
            assert!(!texto.contains("no se pudo leer"), "{args:?} pidio config: {texto}");
            assert!(texto.contains("falta config.toml"), "{args:?}: {texto}");
        }
    } else {
        for args in [&["ruta"][..], &["cola"][..], &["doctor"][..], &["status"][..], &["logs", "sentinela"][..], &["app", "sentinela"][..], &["up", "sentinela", "--sin-bd"][..], &["puertos"][..], &["kaggle", "doctor"][..]] {
            let salida = correr(args)?;
            let texto = format!("{}{}", String::from_utf8_lossy(&salida.stdout), String::from_utf8_lossy(&salida.stderr));
            assert_eq!(salida.status.code(), Some(2), "{args:?}: {texto}");
            assert!(texto.contains("requiere la feature `taller`"), "{args:?}: {texto}");
        }
    }
    let guardia = correr(&["guardia", "comprobar", "sentinela run -- bash -c \"sleep 5\""])?;
    let texto = format!("{}{}", String::from_utf8_lossy(&guardia.stdout), String::from_utf8_lossy(&guardia.stderr));
    assert!(texto.contains("no se duerme"), "guardia: {texto}");
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

#[test]
fn sg210e_problemas_area_y_docs_sync_verificar() -> Result<(), Box<dyn Error>> {
    let raiz = std::env::temp_dir().join(format!("sentinela-area-cli-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&raiz);
    let area = raiz.join("area");
    let casa = raiz.join("casa");
    std::fs::create_dir_all(&area)?;
    std::fs::create_dir_all(casa.join(".agents").join("skills").join("sentinela"))?;
    std::fs::write(area.join("AGENTS.md"), "a".repeat(100))?;
    std::fs::write(area.join("AGENTS-detalle.md"), "## D9. Skills\n\n- `sentinela` — x\n")?;
    std::fs::write(area.join("AGENTS-entornos.md"), "c")?;
    std::fs::write(casa.join(".agents").join("skills").join("sentinela").join("SKILL.md"), "s")?;
    let sin_config = raiz.join("no-existe.toml");
    let correr = |args: &[&str]| -> Result<std::process::Output, Box<dyn Error>> {
        let mut c = bin()?;
        c.args(args)
            .env("SENTINELA_CONFIG", &sin_config)
            .env("SENTINELA_AREA", &area)
            .env("HOME", &casa)
            .env("USERPROFILE", &casa);
        Ok(c.output()?)
    };
    let area_txt = area.to_string_lossy().into_owned();
    let salida = correr(&["problemas", "--area", &area_txt])?;
    let texto = String::from_utf8_lossy(&salida.stdout);
    assert!(salida.status.success(), "problemas --area: {texto}");
    assert!(texto.contains("AGENTS.md") && texto.contains("skills/sentinela/SKILL.md"), "{texto}");
    std::fs::write(area.join("AGENTS.md"), "a".repeat(18_001))?;
    let salida = correr(&["problemas", "--area", &area_txt])?;
    let texto = String::from_utf8_lossy(&salida.stdout);
    assert_eq!(salida.status.code(), Some(1), "{texto}");
    assert!(texto.contains("EXCEDE +1"), "{texto}");
    if cfg!(feature = "taller") {
        let salida = correr(&["docs-sync", "--verificar"])?;
        let texto = format!("{}{}", String::from_utf8_lossy(&salida.stdout), String::from_utf8_lossy(&salida.stderr));
        assert_eq!(salida.status.code(), Some(1), "docs-sync --verificar bloquea: {texto}");
        assert!(texto.contains("exceso +1"), "{texto}");
        std::fs::write(area.join("AGENTS.md"), "a".repeat(100))?;
        let salida = correr(&["docs-sync", "--verificar"])?;
        let texto = String::from_utf8_lossy(&salida.stdout);
        assert!(salida.status.success(), "docs-sync --verificar OK: {texto}");
        assert!(texto.contains("OK"), "{texto}");
    }
    let _ = std::fs::remove_dir_all(&raiz);
    Ok(())
}

#[test]
fn sg210f_respaldo_docs_cli_dry_run_sin_push_y_push() -> Result<(), Box<dyn Error>> {
    if !cfg!(feature = "taller") {
        return Ok(());
    }
    let raiz = std::env::temp_dir().join(format!("sentinela-respaldo-cli-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&raiz);
    let area = raiz.join("area");
    let casa = raiz.join("casa");
    let espejo = raiz.join("espejo");
    let bare = raiz.join("protocolo.git");
    std::fs::create_dir_all(&area)?;
    std::fs::create_dir_all(casa.join(".agents").join("skills").join("demo"))?;
    std::fs::create_dir_all(&espejo)?;
    std::fs::write(area.join("AGENTS.md"), "hola\n")?;
    std::fs::write(area.join("AGENTS-detalle.md"), "detalle\n")?;
    std::fs::write(area.join("AGENTS-entornos.md"), "ent\n")?;
    std::fs::write(casa.join(".agents").join("skills").join("demo").join("SKILL.md"), "skill\n")?;
    let bare_txt = bare.to_string_lossy().into_owned();
    let init = Command::new("git").args(["init", "--bare", "-q", "-b", "main", &bare_txt]).status()?;
    assert!(init.success(), "git init --bare");
    let config = raiz.join("config.toml");
    let bare_cfg = bare_txt.replace('\\', "/");
    let espejo_cfg = espejo.to_string_lossy().replace('\\', "/");
    std::fs::write(&config, format!("[taller]\nhost = \"dev66\"\n[respaldo_docs]\nactivo = true\nrepo_protocolo = \"{bare_cfg}\"\ndir_espejo = \"{espejo_cfg}\"\n"))?;
    let correr = |args: &[&str]| -> Result<std::process::Output, Box<dyn Error>> {
        let mut c = bin()?;
        c.args(args)
            .env("SENTINELA_CONFIG", &config)
            .env("SENTINELA_AREA", &area)
            .env("HOME", &casa)
            .env("USERPROFILE", &casa);
        Ok(c.output()?)
    };
    let commits = |repo: &std::path::Path| -> usize {
        Command::new("git").arg("-C").arg(repo).args(["rev-list", "--count", "HEAD"]).output()
            .map(|s| String::from_utf8_lossy(&s.stdout).trim().parse().unwrap_or(0)).unwrap_or(0)
    };
    // dry-run: enseña el delta sin commitear ni empujar.
    let salida = correr(&["respaldo-docs", "--solo-protocolo", "--dry-run"])?;
    let texto = format!("{}{}", String::from_utf8_lossy(&salida.stdout), String::from_utf8_lossy(&salida.stderr));
    assert!(salida.status.success(), "respaldo-docs --dry-run: {texto}");
    assert!(texto.contains("protocolo/AGENTS.md (+5 chars)"), "{texto}");
    assert_eq!(commits(&bare), 0, "dry-run no empuja");
    // --sin-push: comitea en el espejo local sin empujar.
    let salida = correr(&["respaldo-docs", "--solo-protocolo", "--sin-push"])?;
    let texto = format!("{}{}", String::from_utf8_lossy(&salida.stdout), String::from_utf8_lossy(&salida.stderr));
    assert!(salida.status.success(), "respaldo-docs --sin-push: {texto}");
    assert!(texto.contains("sin push"), "{texto}");
    assert_eq!(commits(&bare), 0, "--sin-push no empuja");
    assert_eq!(commits(&espejo.join("protocolo")), 1, "commit local en el espejo: {texto}");
    // Sin --sin-push: empuja el commit pendiente aunque la fuente no haya cambiado.
    let salida = correr(&["respaldo-docs", "--solo-protocolo"])?;
    let texto = format!("{}{}", String::from_utf8_lossy(&salida.stdout), String::from_utf8_lossy(&salida.stderr));
    assert!(salida.status.success(), "respaldo-docs: {texto}");
    assert_eq!(commits(&bare), 1, "push del commit pendiente: {texto}");
    let _ = std::fs::remove_dir_all(&raiz);
    Ok(())
}

/// SG-219: `--sarif` serializa los mismos hallazgos que `--json` (11 en el corpus con `python_slop.py`, 0 en limpio).
#[test]
fn sg219_sarif_coincide_con_json() -> Result<(), Box<dyn Error>> {
    let corpus = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/bench/fixtures/corpus");
    let dir = std::env::temp_dir().join(format!("sentinela-sarif-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir)?;
    for entrada in std::fs::read_dir(&corpus)? {
        let entrada = entrada?;
        if entrada.path().is_file() { std::fs::copy(entrada.path(), dir.join(entrada.file_name()))?; }
    }
    let sin_config = dir.join("no-existe.toml");
    let correr = |args: &[&str]| -> Result<std::process::Output, Box<dyn Error>> {
        let mut c = bin()?;
        c.args(args).env("SENTINELA_CONFIG", &sin_config).env("SENTINELA_AREA", &dir);
        Ok(c.output()?)
    };
    let raiz = dir.to_string_lossy().into_owned();
    let json = correr(&["check", "--all", "--en-taller", "--raiz", &raiz, "--json"])?;
    assert_eq!(json.status.code(), Some(1), "corpus con hallazgos: {}", String::from_utf8_lossy(&json.stderr));
    let texto = String::from_utf8_lossy(&json.stdout).into_owned();
    let datos: serde_json::Value = serde_json::from_str(&texto[texto.find('{').ok_or("json sin objeto")?..])?;
    let hallazgos = datos["hallazgos"].as_array().ok_or("json sin hallazgos")?;
    assert_eq!(hallazgos.len(), 11, "el corpus da 11 hallazgos en --json");
    let sarif = correr(&["check", "--all", "--en-taller", "--raiz", &raiz, "--sarif"])?;
    assert_eq!(sarif.status.code(), Some(1), "--sarif conserva la salida: {}", String::from_utf8_lossy(&sarif.stderr));
    let salida_sarif = String::from_utf8_lossy(&sarif.stdout).into_owned();
    assert!(salida_sarif.starts_with('{'), "stdout de --sarif debe ser solo el documento: {:?}", &salida_sarif[..salida_sarif.len().min(300)]);
    let doc: serde_json::Value = serde_json::from_str(&salida_sarif)?;
    assert_eq!(doc["version"], "2.1.0");
    let run = &doc["runs"][0];
    assert_eq!(run["tool"]["driver"]["name"], "sentinela");
    let resultados = run["results"].as_array().ok_or("sarif sin results")?;
    assert_eq!(resultados.len(), hallazgos.len(), "un resultado SARIF por hallazgo");
    for (h, r) in hallazgos.iter().zip(resultados) {
        assert_eq!(r["ruleId"], h["regla"]);
        assert_eq!(r["level"], "error");
        assert_eq!(r["message"]["text"], h["mensaje"]);
        let fisica = &r["locations"][0]["physicalLocation"];
        assert_eq!(fisica["artifactLocation"]["uri"], h["ruta"]);
        assert_eq!(fisica["region"]["startLine"], h["linea"]);
    }
    let reglas = run["tool"]["driver"]["rules"].as_array().ok_or("sarif sin rules")?;
    let mut ids: Vec<&str> = Vec::new();
    for r in reglas {
        let id = r["id"].as_str().ok_or("regla sin id")?;
        assert_eq!(r["name"].as_str(), Some(id));
        assert!(!ids.contains(&id), "regla duplicada en rules: {id}");
        ids.push(id);
    }
    for h in hallazgos {
        let regla = h["regla"].as_str().ok_or("hallazgo sin regla")?;
        assert!(ids.contains(&regla), "falta la regla {regla} en tool.driver.rules");
    }
    let limpio = dir.join("limpio");
    std::fs::create_dir_all(limpio.join("src"))?;
    std::fs::write(limpio.join("src/main.rs"), "fn main() {}\n")?;
    let raiz_limpia = limpio.to_string_lossy().into_owned();
    let sarif_limpio = correr(&["check", "--all", "--en-taller", "--raiz", &raiz_limpia, "--sarif"])?;
    assert_eq!(sarif_limpio.status.code(), Some(0), "árbol limpio: {}", String::from_utf8_lossy(&sarif_limpio.stderr));
    let salida_limpia = String::from_utf8_lossy(&sarif_limpio.stdout).into_owned();
    assert!(salida_limpia.starts_with('{'), "stdout limpio de --sarif: {:?}", &salida_limpia[..salida_limpia.len().min(300)]);
    let doc_limpio: serde_json::Value = serde_json::from_str(&salida_limpia)?;
    assert_eq!(doc_limpio["runs"][0]["results"].as_array().map(Vec::len), Some(0));
    assert_eq!(doc_limpio["runs"][0]["tool"]["driver"]["rules"].as_array().map(Vec::len), Some(0));
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

/// V175 (H159 (3)): `--json` trae `seguridad` junto a `reemplazo` y no en hallazgos sin receta.
#[test]
fn v175_json_trae_seguridad_junto_a_reemplazo() -> Result<(), Box<dyn Error>> {
    let corpus = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/bench/fixtures/corpus");
    let dir = std::env::temp_dir().join(format!("sentinela-seguridad-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir)?;
    for entrada in std::fs::read_dir(&corpus)? {
        let entrada = entrada?;
        if entrada.path().is_file() { std::fs::copy(entrada.path(), dir.join(entrada.file_name()))?; }
    }
    let sin_config = dir.join("no-existe.toml");
    let raiz = dir.to_string_lossy().into_owned();
    let mut c = bin()?;
    c.args(["check", "--all", "--en-taller", "--raiz", &raiz, "--json"]).env("SENTINELA_CONFIG", &sin_config).env("SENTINELA_AREA", &dir);
    let salida = c.output()?;
    let texto = String::from_utf8_lossy(&salida.stdout).into_owned();
    let datos: serde_json::Value = serde_json::from_str(&texto[texto.find('{').ok_or("json sin objeto")?..])?;
    let hallazgos = datos["hallazgos"].as_array().ok_or("json sin hallazgos")?;
    let con_reemplazo: Vec<&serde_json::Value> = hallazgos.iter().filter(|h| h.get("reemplazo").is_some()).collect();
    assert!(!con_reemplazo.is_empty(), "el corpus debe traer al menos un reemplazo");
    for h in con_reemplazo.iter().copied() {
        assert_eq!(h["regla"], "comparacion-none");
        assert_eq!(h["seguridad"], "seguro", "reemplazo con seguridad: {h}");
    }
    for h in hallazgos.iter().filter(|h| h.get("reemplazo").is_none()) {
        assert!(h.get("seguridad").is_none(), "sin reemplazo no hay seguridad: {h}");
    }
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}


/// V173: `check --fix` corrige `comparacion-none` en lo tocado y deja el analisis verde.
#[test]
fn v173_check_fix_corrige_comparacion_none() -> Result<(), Box<dyn Error>> {
    let dir = std::env::temp_dir().join(format!("sentinela-fix-cli-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("app"))?;
    std::fs::write(dir.join("app/tarea.py"), "def f(x):\n    if x is None:\n        return 0\n    return x\n")?;
    let git = |args: &[&str]| -> Result<(), Box<dyn Error>> {
        let estado = Command::new("git").args(args).current_dir(&dir).status()?;
        assert!(estado.success(), "git {args:?}");
        Ok(())
    };
    git(&["init", "-q"])?;
    git(&["config", "user.email", "test@example.com"])?;
    git(&["config", "user.name", "test"])?;
    git(&["add", "app/tarea.py"])?;
    git(&["commit", "-qm", "init"])?;
    // El archivo sucio es el que mira el alcance del portatil.
    std::fs::write(dir.join("app/tarea.py"), "def f(x):\n    if x == None:\n        return 0\n    return x\n")?;
    let sin_config = dir.join("no-existe.toml");
    let mut c = bin()?;
    c.args(["check", "--fix"]).current_dir(&dir).env("SENTINELA_CONFIG", &sin_config).env("SENTINELA_AREA", &dir);
    let salida = c.output()?;
    let texto = format!("{}{}", String::from_utf8_lossy(&salida.stdout), String::from_utf8_lossy(&salida.stderr));
    assert_eq!(salida.status.code(), Some(0), "check --fix: {texto}");
    assert!(texto.contains("--fix: 1 línea(s) en 1 archivo(s)"), "resumen de --fix: {texto}");
    assert_eq!(std::fs::read_to_string(dir.join("app/tarea.py"))?, "def f(x):\n    if x is None:\n        return 0\n    return x\n");
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

/// V179 (H159 (2)): `--fix-inseguro` exige `--fix`; con el, el arreglo seguro sigue funcionando.
#[test]
fn v179_fix_inseguro_exige_fix() -> Result<(), Box<dyn Error>> {
    let dir = std::env::temp_dir().join(format!("sentinela-fix-inseguro-cli-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("app"))?;
    let sin_config = dir.join("no-existe.toml");
    let mut c = bin()?;
    c.args(["check", "--fix-inseguro"]).current_dir(&dir).env("SENTINELA_CONFIG", &sin_config).env("SENTINELA_AREA", &dir);
    let salida = c.output()?;
    let texto = format!("{}{}", String::from_utf8_lossy(&salida.stdout), String::from_utf8_lossy(&salida.stderr));
    assert_eq!(salida.status.code(), Some(2), "check --fix-inseguro sin --fix: {texto}");
    assert!(texto.contains("--fix-inseguro requiere --fix"), "{texto}");
    std::fs::write(dir.join("app/tarea.py"), "def f(x):\n    if x is None:\n        return 0\n    return x\n")?;
    let git = |args: &[&str]| -> Result<(), Box<dyn Error>> {
        let estado = Command::new("git").args(args).current_dir(&dir).status()?;
        assert!(estado.success(), "git {args:?}");
        Ok(())
    };
    git(&["init", "-q"])?;
    git(&["config", "user.email", "test@example.com"])?;
    git(&["config", "user.name", "test"])?;
    git(&["add", "app/tarea.py"])?;
    git(&["commit", "-qm", "init"])?;
    std::fs::write(dir.join("app/tarea.py"), "def f(x):\n    if x == None:\n        return 0\n    return x\n")?;
    let mut c = bin()?;
    c.args(["check", "--fix", "--fix-inseguro"]).current_dir(&dir).env("SENTINELA_CONFIG", &sin_config).env("SENTINELA_AREA", &dir);
    let salida = c.output()?;
    let texto = format!("{}{}", String::from_utf8_lossy(&salida.stdout), String::from_utf8_lossy(&salida.stderr));
    assert_eq!(salida.status.code(), Some(0), "check --fix --fix-inseguro: {texto}");
    assert!(texto.contains("--fix: 1 línea(s) en 1 archivo(s)"), "{texto}");
    assert!(!texto.contains("pueden cambiar comportamiento"), "sin recetas inseguras no avisa: {texto}");
    assert_eq!(std::fs::read_to_string(dir.join("app/tarea.py"))?, "def f(x):\n    if x is None:\n        return 0\n    return x\n");
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

/// V169: una ruta del alcance que no esta en HEAD (archivo nuevo sin commitear o borrado
/// commiteado) no puede llenar stderr de `fatal:` de git.
#[test]
fn alcance_con_ruta_fuera_de_head_no_ensucia_stderr() -> Result<(), Box<dyn Error>> {
    let dir = std::env::temp_dir().join(format!("sentinela-alcance-fuera-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("src"))?;
    std::fs::write(dir.join("Cargo.toml"), "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2021\"\n")?;
    std::fs::write(dir.join("src/main.rs"), "fn main() {}\n")?;
    let git = |args: &[&str]| -> Result<(), Box<dyn Error>> {
        let estado = Command::new("git").args(args).current_dir(&dir).output()?;
        assert!(estado.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&estado.stderr));
        Ok(())
    };
    git(&["init", "-q"])?;
    git(&["config", "user.email", "test@example.com"])?;
    git(&["config", "user.name", "test"])?;
    git(&["add", "Cargo.toml", "src/main.rs"])?;
    git(&["commit", "-qm", "init"])?;
    std::fs::write(dir.join("src/nuevo.rs"), "pub fn nuevo() {}\n")?;
    let manifiesto = dir.join("alcance.json");
    let mut c = bin()?;
    c.args(["alcance", "--salida"]).arg(&manifiesto).current_dir(&dir)
        .env("SENTINELA_CONFIG", dir.join("no-existe.toml")).env("SENTINELA_AREA", &dir);
    let alcance = c.output()?;
    let err = String::from_utf8_lossy(&alcance.stderr).into_owned();
    let out = String::from_utf8_lossy(&alcance.stdout).into_owned();
    assert!(!err.contains("fatal"), "stderr con ruido de git: {err}");
    assert_ne!(alcance.status.code(), Some(2), "alcance fallo: {err}");
    assert!(out.contains("alcance escrito"), "sin manifiesto: {out}");
    assert!(manifiesto.is_file(), "no se escribio el manifiesto");
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}


#[test]
fn v176_guardia_comprobar_bloquea_lectura_de_secretos() -> Result<(), Box<dyn Error>> {
    let dir = std::env::temp_dir().join(format!("sentinela-v176-secretos-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir)?;
    let sin_config = dir.join("no-existe.toml");
    let correr = |cmd: &str| -> Result<std::process::Output, Box<dyn Error>> {
        let mut c = bin()?;
        c.args(["guardia", "comprobar", cmd]).current_dir(&dir)
            .env("SENTINELA_CONFIG", &sin_config).env("SENTINELA_AREA", &dir)
            .env("XDG_DATA_HOME", &dir).env("HOME", &dir).env("USERPROFILE", &dir);
        Ok(c.output()?)
    };
    for cmd in ["cat .env", "Get-Content .env", "cat ~/.ssh/id_rsa", "cat ~/.aws/credentials"] {
        let salida = correr(cmd)?;
        let texto = format!("{}{}", String::from_utf8_lossy(&salida.stdout), String::from_utf8_lossy(&salida.stderr));
        assert!(texto.contains("acceso a archivo de secretos") && texto.contains("pásale la ruta exacta"), "{cmd}: {texto}");
    }
    let ssh = correr("cat ~/.ssh/id_rsa")?;
    let texto = format!("{}{}", String::from_utf8_lossy(&ssh.stdout), String::from_utf8_lossy(&ssh.stderr));
    assert!(texto.contains("(~/.ssh/id_rsa)"), "sin ruta exacta: {texto}");
    for cmd in ["cat .env.example", "cat .env.sample", "git status"] {
        let salida = correr(cmd)?;
        let texto = format!("{}{}", String::from_utf8_lossy(&salida.stdout), String::from_utf8_lossy(&salida.stderr));
        assert!(!texto.contains("secretos"), "{cmd}: {texto}");
    }
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}


/// V181 (H153 (1)): `guardia explicar` da regla, accion, motivo y alternativa; `--json` lo estructura.
#[test]
fn v181_guardia_explicar_traza_regla_y_json() -> Result<(), Box<dyn Error>> {
    let dir = std::env::temp_dir().join(format!("sentinela-v181-explicar-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("sentinela"))?;
    std::fs::write(dir.join("sentinela/guardia.estado"), "bloqueo\n")?;
    let sin_config = dir.join("no-existe.toml");
    let correr = |args: &[&str]| -> Result<std::process::Output, Box<dyn Error>> {
        let mut c = bin()?;
        c.args(args).current_dir(&dir)
            .env("SENTINELA_CONFIG", &sin_config).env("SENTINELA_AREA", &dir)
            .env("XDG_DATA_HOME", &dir).env("HOME", &dir).env("USERPROFILE", &dir);
        Ok(c.output()?)
    };
    let ssh = correr(&["guardia", "explicar", "ssh dev66 ls"])?;
    let texto = String::from_utf8_lossy(&ssh.stdout).into_owned();
    assert_eq!(ssh.status.code(), Some(0), "explicar ssh: {texto}");
    assert!(texto.contains("accion: bloquear") && texto.contains("regla: guardia-red"), "{texto}");
    assert!(texto.contains("sugerencia: sentinela run --"), "{texto}");
    let secreto = correr(&["guardia", "explicar", "cat .env"])?;
    let texto = String::from_utf8_lossy(&secreto.stdout).into_owned();
    assert!(texto.contains("regla: guardia-secretos") && texto.contains("pásale la ruta exacta"), "{texto}");
    let permitido = correr(&["guardia", "explicar", "git status"])?;
    let texto = String::from_utf8_lossy(&permitido.stdout).into_owned();
    assert!(texto.contains("accion: permitir") && texto.contains("regla: -"), "{texto}");
    let json = correr(&["guardia", "explicar", "git push --force", "--json"])?;
    let texto = String::from_utf8_lossy(&json.stdout).into_owned();
    let v: serde_json::Value = serde_json::from_str(&texto)?;
    assert_eq!(v["accion"], "bloquear", "{texto}");
    assert_eq!(v["regla"], "guardia-git", "{texto}");
    assert!(v["motivo"].as_str().is_some_and(|m| m.contains("force")), "{texto}");
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}


/// V182 (H153 (2)): `guardia comprobar` y `guardia explicar` muestran regla e intencion.
#[test]
fn v182_guardia_mensajes_con_regla_e_intencion() -> Result<(), Box<dyn Error>> {
    let dir = std::env::temp_dir().join(format!("sentinela-v182-intencion-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("sentinela"))?;
    std::fs::write(dir.join("sentinela/guardia.estado"), "bloqueo\n")?;
    let sin_config = dir.join("no-existe.toml");
    let correr = |args: &[&str]| -> Result<std::process::Output, Box<dyn Error>> {
        let mut c = bin()?;
        c.args(args).current_dir(&dir)
            .env("SENTINELA_CONFIG", &sin_config).env("SENTINELA_AREA", &dir)
            .env("XDG_DATA_HOME", &dir).env("HOME", &dir).env("USERPROFILE", &dir);
        Ok(c.output()?)
    };
    let ssh = correr(&["guardia", "comprobar", "ssh dev66 ls"])?;
    let err = String::from_utf8_lossy(&ssh.stderr).into_owned();
    assert_eq!(ssh.status.code(), Some(75), "comprobar ssh: {err}");
    assert!(err.contains("[regla: guardia-red; intencion: use_alternative]") && err.contains("(o SENTINELA_PASAR=1)"), "{err}");
    let secreto = correr(&["guardia", "comprobar", "cat .env"])?;
    let err = String::from_utf8_lossy(&secreto.stderr).into_owned();
    assert!(err.contains("[regla: guardia-secretos; intencion: manual_only]"), "{err}");
    let permitido = correr(&["guardia", "comprobar", "git status"])?;
    assert_eq!(permitido.status.code(), Some(0));
    let texto = correr(&["guardia", "explicar", "ssh dev66 ls"])?;
    let out = String::from_utf8_lossy(&texto.stdout).into_owned();
    assert!(out.contains("regla: guardia-red") && out.contains("intencion: use_alternative"), "{out}");
    let libre = correr(&["guardia", "explicar", "git status"])?;
    let out = String::from_utf8_lossy(&libre.stdout).into_owned();
    assert!(out.contains("intencion: -"), "{out}");
    let json = correr(&["guardia", "explicar", "git push --force", "--json"])?;
    let out = String::from_utf8_lossy(&json.stdout).into_owned();
    let v: serde_json::Value = serde_json::from_str(&out)?;
    assert_eq!(v["regla"], "guardia-git", "{out}");
    assert_eq!(v["intencion"], "hard_stop", "{out}");
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}
