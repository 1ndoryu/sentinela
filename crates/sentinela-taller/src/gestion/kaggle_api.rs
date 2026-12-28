/*! SG-176 F2: `sentinela kaggle push|status|output` y registro en `motores.log`.

[por que curl y no un cliente HTTP] El binario no arrastra árbol TLS; `curl` está en Windows 11
y en el taller, y el token viaja por `--config -` (nunca en la lista de procesos). El cuerpo JSON
va en un archivo temporal para no exponer el código fuente en `ps` ni pelear con escapes. */

use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use anyhow::{anyhow, bail, Context, Result};
use serde_json::{json, Value};

use super::kaggle::{leer_token, ruta_token, usuario};
use super::kaggle_espera::{esperar_gpu_con, ESPERA_GPU_MAX_S};
use crate::taller::KaggleCfg;

const API: &str = "https://api.kaggle.com/v1/kernels.KernelsApiService";

/// Opciones de `sentinela kaggle push`.
pub struct OpcionesPush<'a> {
    pub ruta: &'a str,
    pub slug: Option<&'a str>,
    pub gpu: bool,
    pub cpu: bool,
    pub internet: bool,
    pub sin_internet: bool,
    pub entrada: Option<&'a str>,
    pub esperar_gpu: bool,
}

/// `sentinela kaggle push`: empaqueta, crea kernel privado y devuelve el ref sin esperar.
pub fn push(op: &OpcionesPush<'_>) -> i32 {
    let inicio = Instant::now();
    let proyecto = proyecto_actual();
    match intentar_push(op) {
        Ok((ref_kernel, version, espera)) => {
            registrar(&proyecto, &format!("kaggle push {ref_kernel}"), "ok", inicio, 0);
            let sufijo = espera.map(|e| format!("; GPU {e}")).unwrap_or_default();
            println!("kaggle: lanzado {ref_kernel} (version {version}{sufijo})");
            0
        }
        Err(e) => {
            registrar(&proyecto, "kaggle push", &format!("error:{}", causa_corta(&e.to_string())), inicio, 0);
            eprintln!("kaggle: {e}");
            1
        }
    }
}

/// `sentinela kaggle status [slug]`: una consulta puntual, sin polling.
pub fn status(slug: Option<&str>) -> i32 {
    let inicio = Instant::now();
    let proyecto = proyecto_actual();
    match intentar_status(slug) {
        Ok((ref_kernel, estado, fallo)) => {
            let res = if estado == "ERROR" { "error:kernel" } else { "ok" };
            registrar(&proyecto, &format!("kaggle status {ref_kernel}"), res, inicio, 0);
            println!("kaggle: {ref_kernel}: {estado}");
            if !fallo.is_empty() { println!("fallo: {fallo}"); }
            0
        }
        Err(e) => {
            registrar(&proyecto, "kaggle status", &format!("error:{}", causa_corta(&e.to_string())), inicio, 0);
            eprintln!("kaggle: {e}");
            1
        }
    }
}

/// `sentinela kaggle output <slug> --destino <dir> [--verificar-sha256 <manifiesto>]`.
pub fn output(slug: Option<&str>, destino: &str, manifiesto: Option<&str>) -> i32 {
    let inicio = Instant::now();
    let proyecto = proyecto_actual();
    match intentar_output(slug, destino, manifiesto) {
        Ok((ref_kernel, archivos, bytes, verificado)) => {
            registrar(&proyecto, &format!("kaggle output {ref_kernel}"), "ok", inicio, bytes);
            if verificado {
                println!("kaggle: {archivos} archivos en {destino} (sha256 OK)");
            } else {
                println!("kaggle: {archivos} archivos en {destino}");
            }
            0
        }
        Err(e) => {
            registrar(&proyecto, "kaggle output", &format!("error:{}", causa_corta(&e.to_string())), inicio, 0);
            eprintln!("kaggle: {e}");
            1
        }
    }
}

fn intentar_push(op: &OpcionesPush<'_>) -> Result<(String, u64, Option<String>)> {
    let cfg = cargar_cfg()?;
    exigir_activo(&cfg)?;
    let ruta_token = ruta_token(&cfg);
    let token = leer_token(&ruta_token)?;
    let usuario = usuario(&ruta_token)?;
    let (owner, slug) = resolver_ref(&cfg, &usuario, op.slug, op.ruta)?;
    let gpu = elegir_gpu(&cfg, op.gpu, op.cpu)?;
    if op.esperar_gpu && !gpu { bail!("--esperar-gpu requiere GPU (no uses --cpu)"); }
    let internet = elegir_internet(op.internet, op.sin_internet)?;
    let (texto, code_file) = empaquetar(Path::new(op.ruta), op.entrada)?;
    let title = titulo_de_slug(&slug);
    let ref_kernel = format!("{owner}/{slug}");
    let mut dir = crate::config::dir_temporal_local();
    dir.push(format!("sentinela-kaggle-{slug}"));
    if dir.exists() {
        std::fs::remove_dir_all(&dir).with_context(|| format!("no se pudo limpiar {}", dir.display()))?;
    }
    std::fs::create_dir_all(&dir).with_context(|| format!("no se pudo crear {}", dir.display()))?;
    let mut ruta_codigo = dir.clone();
    ruta_codigo.push(&code_file);
    std::fs::write(&ruta_codigo, texto.as_bytes())
        .with_context(|| format!("no se pudo escribir {}", code_file))?;
    escribir_metadata(&dir, &ref_kernel, &title, &code_file, gpu, internet)?;
    let cuerpo = json!({
        "slug": ref_kernel,
        "newTitle": title,
        "text": texto,
        "language": "python",
        "kernelType": "script",
        "isPrivate": true,
        "enableGpu": gpu,
        "enableInternet": internet,
        "enableTpu": false,
        "datasetDataSources": [],
        "kernelDataSources": [],
        "competitionDataSources": [],
        "modelDataSources": [],
        "categoryIds": []
    });
    let valor = api_kaggle(&token, "SaveKernel", &cuerpo)?;
    if let Some(error) = valor.get("error").and_then(Value::as_str).filter(|e| !e.is_empty()) {
        bail!("Kaggle rechazó el kernel: {error}");
    }
    let ref_resp = valor.get("ref").and_then(Value::as_str).unwrap_or(ref_kernel.as_str());
    let ref_resp = limpiar_ref(ref_resp);
    let version = valor.get("versionNumber").and_then(Value::as_u64).unwrap_or(0);
    let espera = op.esperar_gpu.then(|| {
        let (owner, slug) = ref_resp.split_once('/').ok_or_else(|| anyhow!("ref de Kaggle inválido: {ref_resp}"))?;
        esperar_gpu_con(|| {
            let cuerpo = json!({ "userName": owner, "kernelSlug": slug });
            let valor = api_kaggle(&token, "GetKernelSessionStatus", &cuerpo)?;
            Ok(valor.get("status").and_then(Value::as_str).unwrap_or("UNKNOWN").to_owned())
        }, ESPERA_GPU_MAX_S, |s| std::thread::sleep(std::time::Duration::from_secs(s)))
    }).transpose()?;
    Ok((ref_resp, version, espera))
}

fn intentar_status(slug: Option<&str>) -> Result<(String, String, String)> {
    let cfg = cargar_cfg()?;
    exigir_activo(&cfg)?;
    let ruta_token = ruta_token(&cfg);
    let token = leer_token(&ruta_token)?;
    let usuario = usuario(&ruta_token)?;
    let (owner, slug) = resolver_slug(slug, &usuario)?;
    let cuerpo = json!({ "userName": owner, "kernelSlug": slug });
    let valor = api_kaggle(&token, "GetKernelSessionStatus", &cuerpo)?;
    let estado = valor.get("status").and_then(Value::as_str).unwrap_or("UNKNOWN").to_owned();
    let fallo = valor.get("failureMessage").and_then(Value::as_str).unwrap_or("").to_owned();
    Ok((format!("{owner}/{slug}"), estado, fallo))
}

fn intentar_output(slug: Option<&str>, destino: &str, manifiesto: Option<&str>) -> Result<(String, usize, u64, bool)> {
    let cfg = cargar_cfg()?;
    exigir_activo(&cfg)?;
    let ruta_token = ruta_token(&cfg);
    let token = leer_token(&ruta_token)?;
    let usuario = usuario(&ruta_token)?;
    let (owner, slug) = resolver_slug(slug, &usuario)?;
    let ref_kernel = format!("{owner}/{slug}");
    let destino = PathBuf::from(destino);
    std::fs::create_dir_all(&destino).with_context(|| format!("no se pudo crear {}", destino.display()))?;
    let mut pagina: Option<String> = None;
    let mut archivos = 0usize;
    let mut bytes = 0u64;
    for _ in 0..20 {
        let mut cuerpo = json!({ "userName": owner, "kernelSlug": slug, "pageSize": 100 });
        if let Some(p) = &pagina { cuerpo["pageToken"] = json!(p); }
        let valor = api_kaggle(&token, "ListKernelSessionOutput", &cuerpo)?;
        if let Some(lista) = valor.get("files").and_then(Value::as_array) {
            for f in lista {
                let url = f.get("url").and_then(Value::as_str).ok_or_else(|| anyhow!("archivo sin url"))?;
                let nombre = f.get("fileName").and_then(Value::as_str).ok_or_else(|| anyhow!("archivo sin fileName"))?;
                let nombre = sanitizar_nombre(nombre)?;
                let ruta = destino.join(&nombre);
                descargar(url, &ruta)?;
                let tam = std::fs::metadata(&ruta).with_context(|| format!("no se pudo leer {}", ruta.display()))?.len();
                bytes = bytes.saturating_add(tam);
                archivos += 1;
            }
        }
        let siguiente = valor.get("nextPageToken").and_then(Value::as_str).unwrap_or("").to_owned();
        if siguiente.is_empty() { break; }
        pagina = Some(siguiente);
    }
    let verificado = manifiesto.is_some();
    if let Some(m) = manifiesto { verificar_manifiesto(Path::new(m), &destino)?; }
    Ok((ref_kernel, archivos, bytes, verificado))
}

fn cargar_cfg() -> Result<KaggleCfg> {
    let ajustes = crate::config::ajustes()?;
    let taller = crate::taller::leer(&ajustes)?;
    Ok(taller.kaggle)
}

fn exigir_activo(cfg: &KaggleCfg) -> Result<()> {
    if !cfg.activo {
        bail!("Kaggle está inactivo: añade [kaggle] activo = true en config.toml");
    }
    Ok(())
}

fn limpiar_ref(crudo: &str) -> String {
    let mut texto = crudo.trim();
    for prefijo in ["https://www.kaggle.com/code/", "https://kaggle.com/code/", "/code/"] {
        if let Some(resto) = texto.strip_prefix(prefijo) { texto = resto; break; }
    }
    texto.trim_start_matches('/').to_owned()
}

fn resolver_ref(cfg: &KaggleCfg, usuario: &str, slug_arg: Option<&str>, ruta: &str) -> Result<(String, String)> {
    let crudo = match slug_arg {
        Some(s) => limpiar_ref(s),
        None => {
            let stem = Path::new(ruta).file_stem().and_then(|s| s.to_str()).unwrap_or("kernel");
            format!("{}-{stem}", cfg.slug_prefijo)
        }
    };
    let (owner, slug_crudo) = match crudo.split_once('/') {
        Some((o, s)) => (o.to_owned(), s.to_owned()),
        None => (usuario.to_owned(), crudo),
    };
    let slug = normalizar_slug(&slug_crudo);
    if slug.is_empty() { bail!("slug vacío"); }
    Ok((owner, slug))
}

fn resolver_slug(slug: Option<&str>, usuario: &str) -> Result<(String, String)> {
    let Some(crudo) = slug else { bail!("falta el slug del kernel (slug o usuario/slug)") };
    let crudo = limpiar_ref(crudo);
    let (owner, slug_crudo) = match crudo.split_once('/') {
        Some((o, s)) => (o.to_owned(), s.to_owned()),
        None => (usuario.to_owned(), crudo.to_owned()),
    };
    let slug = normalizar_slug(&slug_crudo);
    if slug.is_empty() { bail!("slug vacío"); }
    Ok((owner, slug))
}

fn normalizar_slug(crudo: &str) -> String {
    let mut salida = String::new();
    let mut guion = false;
    for c in crudo.trim().to_ascii_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            salida.push(c);
            guion = false;
        } else if !guion && !salida.is_empty() {
            salida.push('-');
            guion = true;
        }
    }
    while salida.ends_with('-') { salida.pop(); }
    if salida.len() > 50 { salida.truncate(50); while salida.ends_with('-') { salida.pop(); } }
    if salida.len() < 5 { salida.push_str("-kernel"); }
    salida
}

fn titulo_de_slug(slug: &str) -> String {
    let mut partes = Vec::new();
    for p in slug.split('-').filter(|p| !p.is_empty()) {
        let mut chars = p.chars();
        if let Some(primero) = chars.next() {
            partes.push(format!("{}{}", primero.to_ascii_uppercase(), chars.as_str()));
        }
    }
    let titulo = partes.join(" ");
    if titulo.len() >= 5 { titulo } else { format!("Sentinela {titulo}") }
}

fn elegir_gpu(cfg: &KaggleCfg, gpu: bool, cpu: bool) -> Result<bool> {
    if gpu && cpu { bail!("elige --gpu o --cpu, no ambos"); }
    Ok(if gpu { true } else if cpu { false } else { cfg.gpu_por_defecto })
}

fn elegir_internet(internet: bool, sin_internet: bool) -> Result<bool> {
    if internet && sin_internet { bail!("elige --internet o --sin-internet, no ambos"); }
    Ok(!sin_internet)
}

fn empaquetar(ruta: &Path, entrada: Option<&str>) -> Result<(String, String)> {
    if ruta.is_file() {
        let texto = std::fs::read_to_string(ruta).with_context(|| format!("no se pudo leer {}", ruta.display()))?;
        let nombre = ruta.file_name().and_then(|n| n.to_str()).unwrap_or("kernel.py").to_owned();
        return Ok((texto, nombre));
    }
    if !ruta.is_dir() { bail!("{} no existe o no es archivo/carpeta", ruta.display()); }
    let entry = match entrada {
        Some(e) => e.to_owned(),
        None if ruta.join("kernel.py").is_file() => "kernel.py".to_owned(),
        None if ruta.join("main.py").is_file() => "main.py".to_owned(),
        None => bail!("la carpeta no tiene kernel.py ni main.py; usa --entrada <archivo.py>"),
    };
    let mut archivos = BTreeMap::new();
    recolectar_py(ruta, ruta, &mut archivos)?;
    if !archivos.contains_key(&entry.replace('\\', "/")) {
        bail!("la entrada {entry} no está entre los .py de {}", ruta.display());
    }
    let files_json = serde_json::to_string(&archivos)?;
    let entry_json = serde_json::to_string(&entry.replace('\\', "/"))?;
    let wrapper = format!(
        "import json, pathlib, runpy, sys\nFILES = {files_json}\nBASE = pathlib.Path('/kaggle/temp/sentinela_src')\nfor name, content in FILES.items():\n    p = BASE / name\n    p.parent.mkdir(parents=True, exist_ok=True)\n    p.write_text(content, encoding='utf-8')\nENTRY = BASE / {entry_json}\nsys.path.insert(0, str(ENTRY.parent))\nsys.path.insert(0, str(BASE))\nrunpy.run_path(str(ENTRY), run_name='__main__')\n"
    );
    Ok((wrapper, "kernel.py".to_owned()))
}

fn recolectar_py(dir: &Path, base: &Path, salida: &mut BTreeMap<String, String>) -> Result<()> {
    for entrada in std::fs::read_dir(dir).with_context(|| format!("no se pudo leer {}", dir.display()))? {
        let entrada = entrada?;
        let nombre = entrada.file_name();
        if nombre.to_string_lossy().starts_with('.') { continue; }
        let tipo = entrada.file_type()?;
        if tipo.is_symlink() { continue; }
        let ruta = entrada.path();
        if tipo.is_dir() {
            recolectar_py(&ruta, base, salida)?;
        } else if ruta.extension().and_then(|e| e.to_str()) == Some("py") {
            let rel = ruta.strip_prefix(base).map_err(|e| anyhow!("ruta fuera de la carpeta: {e}"))?;
            let clave = rel.to_string_lossy().replace('\\', "/");
            let texto = std::fs::read_to_string(&ruta).with_context(|| format!("no se pudo leer {}", ruta.display()))?;
            salida.insert(clave, texto);
        }
    }
    Ok(())
}

fn escribir_metadata(dir: &Path, ref_kernel: &str, title: &str, code_file: &str, gpu: bool, internet: bool) -> Result<()> {
    let meta = json!({
        "id": ref_kernel,
        "title": title,
        "code_file": code_file,
        "language": "python",
        "kernel_type": "script",
        "is_private": true,
        "enable_gpu": gpu,
        "enable_internet": internet,
        "dataset_sources": [],
        "competition_sources": [],
        "kernel_sources": [],
        "model_sources": []
    });
    let ruta = dir.join("kernel-metadata.json");
    std::fs::write(&ruta, serde_json::to_string_pretty(&meta)?)
        .with_context(|| format!("no se pudo escribir {}", ruta.display()))
}

fn api_kaggle(token: &str, metodo: &str, cuerpo: &Value) -> Result<Value> {
    let mut body_path = crate::config::dir_temporal_local();
    body_path.push(format!(
        "sentinela-kaggle-body-{}-{}.json",
        std::process::id(),
        SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0)
    ));
    std::fs::write(&body_path, serde_json::to_vec(cuerpo)?)
        .with_context(|| format!("no se pudo escribir {}", body_path.display()))?;
    let config = format!(
        "url = \"{API}/{metodo}\"\nheader = \"Authorization: Bearer {token}\"\nheader = \"Content-Type: application/json\"\nrequest = \"POST\"\n"
    );
    let data_arg = format!("@{}", body_path.display());
    let mut hijo = Command::new("curl")
        .args(["-sS", "--max-time", "60", "--config", "-", "--data-binary", data_arg.as_str(), "-w", "\n%{http_code}"])
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped())
        .spawn().map_err(|e| anyhow!("no se pudo lanzar curl: {e}"))?;
    if let Some(mut entrada) = hijo.stdin.take() {
        entrada.write_all(config.as_bytes()).map_err(|e| anyhow!("no se pudo enviar la config a curl: {e}"))?;
    }
    let salida = hijo.wait_with_output().map_err(|e| anyhow!("curl terminó mal: {e}"))?;
    if let Err(e) = std::fs::remove_file(&body_path) {
        eprintln!("aviso: no se pudo borrar {}: {e}", body_path.display());
    }
    let texto = String::from_utf8_lossy(&salida.stdout);
    let (cuerpo_resp, codigo) = texto.rsplit_once('\n').unwrap_or((texto.as_ref(), "0"));
    let http_ok = codigo.trim().parse::<u16>().is_ok_and(|c| (200..300).contains(&c));
    if !salida.status.success() || !http_ok {
        let stderr = String::from_utf8_lossy(&salida.stderr);
        let detalle = if cuerpo_resp.trim().is_empty() { stderr.trim() } else { cuerpo_resp.trim() };
        bail!("Kaggle {metodo}: HTTP {}: {}", codigo.trim(), truncar(detalle, 300));
    }
    serde_json::from_str(cuerpo_resp).map_err(|e| anyhow!("Kaggle {metodo}: respuesta no JSON ({e})"))
}

fn descargar(url: &str, destino: &Path) -> Result<()> {
    let destino_txt = destino.display().to_string();
    let salida = Command::new("curl")
        .args(["-sS", "-L", "--fail", "--max-time", "300", "-o", destino_txt.as_str(), url])
        .output().map_err(|e| anyhow!("no se pudo lanzar curl: {e}"))?;
    if !salida.status.success() {
        bail!("descarga falló ({}): {}", salida.status.code().unwrap_or(-1), truncar(String::from_utf8_lossy(&salida.stderr).trim(), 200));
    }
    Ok(())
}

fn sanitizar_nombre(nombre: &str) -> Result<String> {
    if nombre.is_empty() || nombre == "." || nombre == ".." || nombre.contains('/') || nombre.contains('\\') {
        bail!("nombre de archivo inseguro: {nombre}");
    }
    Ok(nombre.to_owned())
}

fn leer_manifiesto(ruta: &Path) -> Result<BTreeMap<String, String>> {
    let texto = std::fs::read_to_string(ruta).with_context(|| format!("no se pudo leer {}", ruta.display()))?;
    let valor: Value = serde_json::from_str(&texto).with_context(|| format!("{} no es JSON válido", ruta.display()))?;
    let mut mapa = BTreeMap::new();
    if let Some(lista) = valor.get("files").and_then(Value::as_array) {
        for f in lista {
            let nombre = f.get("name").or_else(|| f.get("file")).or_else(|| f.get("fileName")).and_then(Value::as_str);
            let hash = f.get("sha256").and_then(Value::as_str);
            match (nombre, hash) {
                (Some(n), Some(h)) => { mapa.insert(n.to_owned(), h.to_owned()); }
                _ => bail!("entrada de manifiesto sin name/sha256: {f}"),
            }
        }
    } else if let Some(hash) = valor.get("sha256").and_then(Value::as_str) {
        let nombre = valor.get("name").or_else(|| valor.get("file")).or_else(|| valor.get("fileName")).and_then(Value::as_str);
        if let Some(n) = nombre { mapa.insert(n.to_owned(), hash.to_owned()); }
    } else if let Some(obj) = valor.as_object() {
        for (k, v) in obj {
            if let Some(h) = v.as_str() { mapa.insert(k.clone(), h.to_owned()); }
        }
    }
    if mapa.is_empty() { bail!("{} no tiene entradas nombre→sha256", ruta.display()); }
    Ok(mapa)
}

fn verificar_manifiesto(ruta: &Path, destino: &Path) -> Result<()> {
    for (nombre, esperado) in leer_manifiesto(ruta)? {
        let nombre = sanitizar_nombre(&nombre)?;
        let archivo = destino.join(&nombre);
        let real = crate::transporte::sha256_local(&archivo)
            .with_context(|| format!("falta {} para verificar sha256", archivo.display()))?;
        if !real.eq_ignore_ascii_case(&esperado) {
            bail!("sha256 no coincide para {nombre}: esperado {esperado}, real {real}");
        }
    }
    Ok(())
}

fn proyecto_actual() -> String {
    std::env::current_dir().ok().and_then(|d| d.file_name().map(|n| n.to_string_lossy().into_owned())).unwrap_or_else(|| "sentinela".into())
}

fn registrar(proyecto: &str, cmd: &str, resultado: &str, inicio: Instant, bytes: u64) {
    crate::uso::registrar_motor("kaggle-gpu", proyecto, cmd, resultado, inicio.elapsed().as_secs(), 0, bytes, 0.0);
}

fn causa_corta(texto: &str) -> String {
    let limpio: String = texto.chars().map(|c| if matches!(c, '\t' | '\n' | '\r') { ' ' } else { c }).collect();
    truncar(limpio.trim(), 160)
}

fn truncar(texto: &str, max: usize) -> String {
    if texto.chars().count() <= max { return texto.to_owned(); }
    texto.chars().take(max).collect::<String>() + "…"
}


#[cfg(test)]
#[path = "kaggle_api_pruebas.rs"]
mod pruebas;
