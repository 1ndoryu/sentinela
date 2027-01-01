//! SG-95/SG-229: preparacion (con el precompilado frio en Colab) y causa de la celda Colab.
//! Vive fuera de colab.rs para que ese archivo no pase de 450 lineas efectivas (archivo-enorme).

use std::path::Path;
use std::time::Instant;

use crate::contexto::Contexto;
use crate::ficha::{Argv, Ficha};
use crate::{cita, comandos, transporte};

use super::Clase;

/// OVFAIL: resultado de `run --colab` con su clase, la causa y el detalle del error, para que el
/// precompilar frío distinga un error de código (determinista) de un fallo de infraestructura.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SalidaRun {
    pub rc: i32,
    pub clase: Clase,
    pub causa: String,
    pub detalle: Vec<String>,
}

/// OVFAIL: qué hacer tras el intento del precompilar frío en el pool.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum TrasPool {
    Entregado,
    /// Error de código (determinista): se muestra y no se reintenta en la 66.
    FalloDeCodigo { rc: i32, detalle: String },
    /// Infraestructura o cuota: cae a la 66 como siempre, con el motivo en el aviso.
    CaerALa66(String),
}

/// OVFAIL: clasifica el resultado del pool para el precompilar frío. Solo un fallo de
/// infraestructura o de cuota cae a la 66; un error de compilación da el mismo resultado en
/// cualquier motor y no debe ocupar `cm-heavy` de rebote.
pub(crate) fn tras_pool(r: &SalidaRun, descargado: bool) -> TrasPool {
    if r.rc == 0 && descargado { return TrasPool::Entregado; }
    match r.clase {
        Clase::Codigo(0) => TrasPool::CaerALa66("sin binario publicado".to_owned()),
        Clase::Codigo(n) => TrasPool::FalloDeCodigo { rc: n, detalle: if r.detalle.is_empty() { r.causa.clone() } else { r.detalle.join("\n") } },
        Clase::Infra => TrasPool::CaerALa66(format!("infra: {}", r.causa)),
        Clase::CuotaAgotada => TrasPool::CaerALa66(if r.causa.is_empty() { "cuota agotada".to_owned() } else { format!("cuota agotada: {}", r.causa) }),
    }
}

/// SG-229: resultado que el intento del precompilar frío deja en `overflow.log`.
pub(crate) fn resultado_intento_pool(t: &TrasPool) -> String {
    match t {
        TrasPool::Entregado => "ok".to_owned(),
        TrasPool::FalloDeCodigo { rc, detalle } => format!("error:{rc}:{}", causa_en_cola(detalle)),
        TrasPool::CaerALa66(motivo) => format!("sin-binario:{motivo}"),
    }
}

/// COLABGLIBC: ¿la puerta de glibc deja bajar el precompilar frío a Colab? La glibc de la VM sale
/// de `overflow.log` o de una sonda al momento; si deniega, se avisa en el `up` (antes callaba).
pub(crate) fn colab_frio_permite(id: &str, ajustes: &crate::config::Ajustes, dev66: Option<(u32, u32)>) -> bool {
    let vm = super::estado::ultima_glibc_vm().or_else(|| super::colab_cli::glibc_vm_ahora(ajustes));
    decidir_frio_colab(id, &ajustes.host, vm, dev66)
}

/// SG-229: decide la puerta de glibc y, si deniega, deja en `overflow.log` la fila
/// `omitido:glibc` con el motivo (sin depender de la sonda, para poder probarla).
fn decidir_frio_colab(id: &str, host: &str, vm: Option<(u32, u32)>, dev66: Option<(u32, u32)>) -> bool {
    match crate::comandos::motivo_denegacion_colab(vm, dev66) {
        None => true,
        Some(motivo) => {
            eprintln!("[up {id}] precompilar: Colab omitido por glibc ({motivo}); sigo en {host} con cm-heavy");
            super::estado::registrar_precompilar(id, &format!("omitido:glibc: {motivo}"), 0);
            false
        }
    }
}

/// COLABGLIBC: resultado de `run --colab` cuando no hubo hueco en el pool: sin sesiones vivas
/// (consulta fiable y ningún worker vivo) se dice eso y el llamante cae a la 66 sin esperar.
pub(crate) fn sin_hueco_pool(sin_vivas: bool, espera_s: u64, titulares: String) -> SalidaRun {
    let causa = if sin_vivas { "sin sesiones Colab vivas".to_owned() } else { format!("pool ocupado tras {espera_s} s") };
    eprintln!("sentinela run --colab: {causa} ({titulares}); {}", if sin_vivas { "cae a la 66 sin esperar" } else { "reintenta en unos minutos o sube --espera-s" });
    SalidaRun { rc: 75, clase: Clase::CuotaAgotada, causa, detalle: Vec::new() }
}

/// COLABGLIBC: ¿la consulta de sesiones vivas salió bien y ninguno de estos workers está vivo?
/// Entonces esperar no crea la sesión: tras probar cajas se sale al instante (antes: 300 s mudos).
pub(super) fn sin_sesiones_vivas(vivas: &Option<Vec<String>>, workers: &[crate::taller::TrabajadorOverflow], gpu: bool) -> bool {
    !gpu && vivas.is_some() && workers.iter().all(|w| !super::colab_cli::sesion_viva_ok(w, vivas))
}

/// SG-47/SG-105/SG-148: clase de un resultado de celda Colab (movida de colab.rs en V160).
pub(super) fn clasificar_salida_colab(codigo: i32, cola: &str) -> Clase {
    // SG-105: Allocation refused cierra con RC=0 sin correr el comando: es infra, no verde.
    if cola.contains("Allocation refused") { return Clase::Infra; }
    // SG-148: un timeout del trabajo largo no es infra ni se reintenta en otro worker.
    if cola.contains("__SENTINELA_COLAB_TIMEOUT__=1") { return Clase::Codigo(124); }
    if let Some(rc) = extraer_marcador_i32(cola, "__SENTINELA_COLAB_RC__=") {
        return if rc == 0 { Clase::Codigo(0) } else { super::clasificar(rc, cola) };
    }
    // SG-47: sin marcador, la celda remota nunca terminó el comando (p. ej. `Allocation
    // refused` al pedir una sesión de más); la salida final no debe contar como éxito.
    let _ = codigo;
    if super::es_cuota_agotada(cola) {
        Clase::CuotaAgotada
    } else {
        Clase::Infra
    }
}

/// SG-139: linea de infraestructura que no es causa: marcadores de la celda, avisos `[colab]`
/// y el bloque de saldo de `colab usage`. El stall si es causa y se conserva.
pub(super) fn es_ruido_celda(l: &str) -> bool {
    let t = l.trim();
    if t.contains("__SENTINELA_COLAB_STALL__") { return false; }
    t.contains("__SENTINELA_COLAB_")
        || t.starts_with("[colab]")
        || t.starts_with("colab:")
        || t.starts_with("[colab-prep]")
        || t.starts_with("[sentinela ->")
        || t.starts_with("Current balance:")
        || t.starts_with("Usage rate:")
        || t.starts_with("Active assignments:")
}

/// SG-223: aviso informativo de `systemd-run` («Running as unit: …») que `run --out` no debe guardar.
pub(super) fn es_ruido_systemd(l: &str) -> bool { l.trim_start().starts_with("Running as unit: ") }
/// V85: linea gigante de base64/binario (p. ej. `base64 -w0` de un artefacto) que no es
/// una causa legible y que ademas puede contener `error`/`failed` por azar.
fn es_base64_gigante(l: &str) -> bool {
    let t = l.trim();
    t.len() >= 1024 && t.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'='))
}

/// V85: un tamano suelto (p. ej. la salida de `stat -c %s`) no es una causa; suele quedar
/// como ultima linea cuando la salida binaria grande se corta antes de terminar.
fn es_tamano_suelto(l: &str) -> bool {
    let t = l.trim();
    !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit()) && t.parse::<u64>().map(|n| n >= 1024).unwrap_or(false)
}

/// V88: un resumen de test OK (`0 failed`) contiene «failed» pero no es una causa de fallo.
fn es_resumen_test_ok(l: &str) -> bool {
    let t = l.trim();
    t.starts_with("test result: ok.") && t.contains(" 0 failed")
}

/// V88: aviso generico de tar que tapa el error real (suele estar en una linea anterior).
fn es_aviso_tar_generico(l: &str) -> bool {
    l.trim().starts_with("tar: Error exit delayed from previous errors")
}

/// SG-228: diagnóstico propio de la celda que `es_ruido_celda` calla pero que sí es una causa
/// legible (`colab: error: sin RC tras reconexión…`, `colab: tiempo agotado tras 600s…`).
fn es_diagnostico_colab(l: &str) -> bool {
    let t = l.trim();
    t.starts_with("colab: error:") || t.starts_with("colab: tiempo agotado") || t.starts_with("colab: celda muda")
}

/// SG-228: hasta dónde llegó la celda según sus marcadores cuando no hay RC ni diagnóstico;
/// evita el «sin causa legible» seco si el marcador ya dice algo (arranque, subida).
fn etapa_por_marcadores(cola: &str) -> String {
    let valor = |prefijo: &str| cola.lines().rev().find_map(|l| l.trim().strip_prefix(prefijo)).map(|v| v.trim().to_owned());
    if valor("__SENTINELA_COLAB_TIMEOUT__=").as_deref() == Some("1") { return "sin RC (tiempo agotado)".to_owned(); }
    let mut partes: Vec<String> = Vec::new();
    if let Some(b) = valor("__SENTINELA_COLAB_BOOT__=") { partes.push(format!("arranque {b} s")); }
    if let Some(u) = valor("__SENTINELA_COLAB_UPLOAD_S__=") { partes.push(format!("subida {u} s")); }
    if partes.is_empty() { return "sin causa legible (solo marcadores de arranque)".to_owned(); }
    format!("sin RC tras {}", partes.join(", "))
}

/// SG-95 + SG-139 + V85 + V88: causa real de la cola (primera linea de error/stall/refused desde
/// el final, saltando el ruido de infraestructura, las lineas gigantes de base64, el resumen de
/// test OK y el aviso generico de tar; si no hay ninguna, la ultima linea util). Sin tabuladores.
/// SG-228: `error:`/`-->` mandan sobre `warning:`, y el diagnóstico de la celda no es ruido.
pub(super) fn causa_en_cola(cola: &str) -> String {
    let limpia = |l: &str| l.chars().filter(|c| *c != '\t').take(160).collect::<String>();
    let intereses = ["error", "stall", "refused", "not found", "ALLOCATE", "failed"];
    let base64 = cola.lines().any(es_base64_gigante);
    let util = |l: &str| !l.trim().is_empty() && l.chars().any(|c| c.is_alphanumeric()) && (!es_ruido_celda(l) || es_diagnostico_colab(l)) && !es_base64_gigante(l) && !es_resumen_test_ok(l) && !es_aviso_tar_generico(l);
    // OVFAIL + SG-228: primero un error de verdad (`error[…]:`), luego su ubicación (`--> `);
    // un aviso como «warning: build failed…» no gana a ninguno de los dos.
    for linea in cola.lines().rev() {
        let t = linea.trim();
        if util(linea) && (t.starts_with("error[") || t.starts_with("error:")) { return limpia(t); }
    }
    for linea in cola.lines().rev() {
        let t = linea.trim();
        if util(linea) && t.starts_with("--> ") { return limpia(t); }
    }
    for linea in cola.lines().rev() {
        if util(linea) && !linea.trim_start().starts_with("warning:") && linea.to_ascii_lowercase().contains("error") { return limpia(linea.trim()); }
    }
    for linea in cola.lines().rev() {
        if !util(linea) { continue; }
        let baja = linea.to_ascii_lowercase();
        if intereses.iter().any(|i| baja.contains(i)) { return limpia(linea.trim()); }
    }
    if let Some(l) = cola.lines().rev().find(|l| util(l)) {
        if es_tamano_suelto(l) {
            return if base64 { "salida binaria/base64 grande; usa 'sentinela run --out <archivo>'" } else { "salida truncada o sin causa legible; usa 'sentinela run --out <archivo>'" }.to_owned();
        }
        return limpia(l.trim());
    }
    if base64 { return "salida binaria/base64 grande; usa 'sentinela run --out <archivo>'".to_owned(); }
    if cola.lines().any(es_resumen_test_ok) { return "celda sin RC tras resumen de test OK".to_owned(); }
    if cola.lines().any(es_aviso_tar_generico) { return "tar falló sin causa legible".to_owned(); }
    if cola.lines().any(es_ruido_celda) {
        let etapa = cola.lines().rev().find_map(|l| l.trim().strip_prefix("[colab-prep] ")).map(str::trim).filter(|s| !s.is_empty());
        return match etapa {
            Some(e) => format!("celda sin causa legible (llegó a [colab-prep] {e}; sin RC)"),
            None => format!("celda {}", etapa_por_marcadores(cola)),
        };
    }
    "sin-salida".to_owned()
}

/// OVFAIL: líneas de un error de compilación para enseñar en el `up` (cabeceras `error…` y sus
/// `--> archivo:línea`), sin ruido y acotadas; vacío si la salida no trae errores de ese tipo.
pub(super) fn detalle_de_error(cola: &str, max: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for linea in cola.lines() {
        let t = linea.trim();
        if !(t.starts_with("error[") || t.starts_with("error:") || t.starts_with("--> ")) || es_ruido_celda(t) { continue; }
        let limpia: String = t.chars().filter(|c| *c != '\t').take(160).collect();
        if out.last() == Some(&limpia) { continue; }
        out.push(limpia);
        if out.len() >= max { break; }
    }
    out
}

/// SG-95: targets a preparar en la VM: wasm32 siempre (replica-wasm) + los `--target` del plan.
pub(super) fn targets_de_plan(args: &[String]) -> Vec<String> {
    let mut out: Vec<String> = vec!["wasm32-unknown-unknown".to_owned()];
    let valido = |t: &str| !t.is_empty() && t.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let t = if a == "--target" { it.next().map(String::as_str) } else { a.strip_prefix("--target=") };
        if let Some(t) = t.filter(|t| valido(t)) { if !out.iter().any(|x| x == t) { out.push(t.to_owned()); } }
    }
    out
}


/// Adapta rutas del target de la 66 a /content/target/<id> dentro de Colab (movida desde colab.rs, SG-115).
pub(super) fn reescribir_rutas_target(linea: &str, seguro: &str) -> String {
    let mut out = String::with_capacity(linea.len());
    let mut resto = linea;
    while let Some(pos) = resto.find("/var/tmp/glory-target/") {
        out.push_str(&resto[..pos]);
        let tras = &resto[pos + "/var/tmp/glory-target/".len()..];
        let fin = tras.find('/').unwrap_or(tras.len());
        out.push_str("/content/target/");
        out.push_str(seguro);
        resto = &tras[fin..];
    }
    out.push_str(resto);
    out
}

pub(super) fn extraer_marcador_i32(texto: &str, prefijo: &str) -> Option<i32> {
    texto.lines().rev().find_map(|l| l.trim().strip_prefix(prefijo)?.trim().parse::<i32>().ok())
}

pub(super) fn extraer_marcador_u64(texto: &str, prefijo: &str) -> Option<u64> {
    texto.lines().rev().find_map(|l| l.trim().strip_prefix(prefijo)?.trim().parse::<u64>().ok())
}

pub(super) fn base64_ascii(datos: &[u8]) -> String {
    const TAB: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(datos.len().div_ceil(3) * 4);
    for c in datos.chunks(3) {
        let b0 = c[0] as usize;
        let b1 = *c.get(1).unwrap_or(&0) as usize;
        let b2 = *c.get(2).unwrap_or(&0) as usize;
        s.push(TAB[b0 >> 2] as char);
        s.push(TAB[((b0 & 3) << 4) | (b1 >> 4)] as char);
        s.push(if c.len() > 1 { TAB[((b1 & 15) << 2) | (b2 >> 6)] as char } else { '=' });
        s.push(if c.len() > 2 { TAB[b2 & 63] as char } else { '=' });
    }
    s
}

/// SG-209: preflight de `cargo-xwin` en Colab. El caché de `/content/cargo` puede traer
/// `cargo-xwin` en una VM nueva sin `lld`/`llvm`/`clang`, sin el target `x86_64-pc-windows-msvc`
/// ni los symlinks `clang-cl`/`llvm-ar`; el `if [ ! -x cargo-xwin ]` anterior se lo saltaba todo
/// y `cargo xwin` fallaba con un error opaco. Cada pieza se comprueba aparte y si falta algo se
/// avisa por stderr con `[colab-prep] xwin: falta ...`.
pub(super) fn xwin_setup() -> &'static str {
    "export XWIN_CACHE_DIR=/content/xwin-cache; \
     if ! command -v ld.lld >/dev/null 2>&1 || ! command -v clang >/dev/null 2>&1 || ! { command -v llvm-ar >/dev/null 2>&1 || command -v llvm-ar-18 >/dev/null 2>&1; }; then \
       apt-get update -qq >/dev/null 2>&1 || sudo apt-get update -qq >/dev/null 2>&1; \
       apt-get install -y -qq --no-install-recommends lld llvm clang >/dev/null 2>&1 || sudo apt-get install -y -qq --no-install-recommends lld llvm clang >/dev/null 2>&1; \
     fi; \
     command -v clang-cl >/dev/null 2>&1 || ln -sf \"$(command -v clang-cl-18 2>/dev/null || command -v clang)\" /content/cargo/bin/clang-cl 2>/dev/null || true; \
     command -v llvm-ar >/dev/null 2>&1 || ln -sf \"$(command -v llvm-ar-18 2>/dev/null || command -v llvm-ar)\" /content/cargo/bin/llvm-ar 2>/dev/null || true; \
     rustup target list --installed 2>/dev/null | grep -qx x86_64-pc-windows-msvc || rustup target add x86_64-pc-windows-msvc >/dev/null 2>&1 || true; \
     if [ ! -x /content/cargo/bin/cargo-xwin ]; then cargo install --locked cargo-xwin --version 0.25.0 >/dev/null 2>&1 || true; fi; \
     { command -v cargo-xwin >/dev/null 2>&1 && command -v clang-cl >/dev/null 2>&1 && command -v llvm-ar >/dev/null 2>&1; } || echo \"[colab-prep] xwin: falta cargo-xwin, clang-cl o llvm-ar; revisa apt/rustup\" >&2; "
}

/// Binario candidato a compilar en Colab: una sola orden 'cargo build' con '--bin' (o un único
/// binario publicado conocido). Cualquier otra forma compila en la 66, como hasta ahora.
pub(crate) fn binario_colab_candidato(precompilar: &[Argv], bins: &[String]) -> Option<String> {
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
    let mut sesiones: Vec<String> = super::colab::sesiones_desde(&ctx.taller.overflow.trabajadores);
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

/// OVFAIL: intento del precompilar frío en el pool. `Ok(Some(..))` = binario entregado; `Ok(None)` =
/// toca caer a la 66; `Err` = error de código (determinista: no se reintenta en la 66).
pub(crate) fn intento_en_pool(ctx: &Contexto, ficha: &Ficha, raiz: &Path, bins: &[String]) -> anyhow::Result<Option<(Vec<String>, bool)>> {
    let Some(bin) = binario_colab_candidato(&ficha.precompilar, bins) else { return Ok(None); };
    let argv = &ficha.precompilar[0];
    let t = Instant::now();
    eprintln!("[up {}] precompilar frío en Colab ({}…): no retiene cm-heavy", ficha.id, argv.join(" "));
    // SG-229: el intento y su resultado quedan en `overflow.log` (antes no había fila propia).
    super::estado::registrar_precompilar(&ficha.id, "inicio", 0);
    let linea = format!("export SQLX_OFFLINE=true CARGO_INCREMENTAL=0; {}", crate::cita::unir(argv));
    let comando_colab = vec!["bash".to_owned(), "-lc".to_owned(), linea];
    let r = super::colab::correr_run_en_colab_detalle(ctx, &ficha.id, raiz, &comando_colab, None, false, false, &[]);
    let tras = tras_pool(&r, r.rc == 0 && descargar_binario_colab(ctx, ficha, &bin));
    super::estado::registrar_precompilar(&ficha.id, &resultado_intento_pool(&tras), t.elapsed().as_secs());
    match tras {
        TrasPool::Entregado => {
            crate::ciclo::preparar::registrar_paso(&ficha.id, "precompilar-colab", t.elapsed().as_secs(), true);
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

/// SG-229: ¿toca intentar el frío en el pool? Un frío sin candidato (varias órdenes o sin
/// `cargo build`) deja su fila `omitido:sin-candidato`; con candidato decide la puerta de glibc.
pub(crate) fn frio_al_pool(id: &str, frio: bool, candidato: bool, permite: impl FnOnce() -> bool) -> bool {
    if !frio { return false; }
    if !candidato {
        super::estado::registrar_precompilar(id, "omitido:sin-candidato", 0);
        return false;
    }
    permite()
}

#[cfg(test)]
mod pruebas {
    /// SG-139: los marcadores y el saldo no pueden ser la causa; el error real manda.
    #[test]
    fn sg139_causa_sin_marcadores_ni_ready() {
        use super::causa_en_cola;
        let solo_ruido = "__SENTINELA_COLAB_BOOT__=0\n[colab] Session READY.\nCurrent balance: 560 CU\nUsage rate: 0.52/hr\nActive assignments: 2\n";
        let causa = causa_en_cola(solo_ruido);
        assert!(!causa.contains("BOOT"), "{causa}");
        assert!(!causa.contains("READY"), "{causa}");
        assert!(!causa.contains("balance"), "{causa}");
        let con_error = "error[E0308]: mismatched types\n__SENTINELA_COLAB_RC__=101\n[colab] celda en curso";
        assert_eq!(causa_en_cola(con_error), "error[E0308]: mismatched types");
        assert!(causa_en_cola("__SENTINELA_COLAB_STALL__=1 sin salida en 240s").contains("STALL"));
        assert!(super::es_ruido_celda("colab: reconectando websocket (reintento 1/1)..."));
        assert!(super::es_ruido_celda("[colab] celda en curso en 'taller-gpu': 15s sin salida nueva"));
    }


    #[test]
    fn sg159_causa_ignora_lineas_sin_alfanumericos() {
        use super::causa_en_cola;
        assert_eq!(causa_en_cola("]\n"), "sin-salida");
        assert_eq!(causa_en_cola("error real\n]\n"), "error real");
        assert_eq!(causa_en_cola("]\nlinea real"), "linea real");
    }

    #[test]
    fn sg188_causa_base64_gigante_usa_out() {
        use super::causa_en_cola;
        let b64 = "A".repeat(2048);
        let esperado = "salida binaria/base64 grande; usa 'sentinela run --out <archivo>'";
        assert_eq!(causa_en_cola(&format!("27198976\n{b64}")), esperado);
        assert_eq!(causa_en_cola(&format!("{b64}\n27198976")), esperado);
        assert_eq!(causa_en_cola(&format!("error: fallo real\n{b64}")), "error: fallo real");
        let con_error_azaro = format!("{}error{}", "A".repeat(1024), "B".repeat(1024));
        assert_eq!(causa_en_cola(&con_error_azaro), esperado);
        let larga = format!("{} texto con espacios", "x".repeat(2048));
        assert_eq!(causa_en_cola(&larga), larga.chars().take(160).collect::<String>());
        let truncada = "salida truncada o sin causa legible; usa 'sentinela run --out <archivo>'";
        assert_eq!(causa_en_cola("27198976"), truncada);
        assert_eq!(causa_en_cola("error real\n27198976"), "error real");
        assert_eq!(causa_en_cola("linea uno\n42"), "42");
    }

    #[test]
    fn v88_causa_ignora_resumen_test_ok_y_tar_generico() {
        use super::causa_en_cola;
        let resumen = "test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 294 filtered out; finished in 0.00s";
        assert_eq!(causa_en_cola(resumen), "celda sin RC tras resumen de test OK");
        assert_eq!(causa_en_cola(&format!("error: fallo real\n{resumen}")), "error: fallo real");
        let tar = "tar: Error exit delayed from previous errors";
        assert_eq!(causa_en_cola(tar), "tar falló sin causa legible");
        assert_eq!(causa_en_cola(&format!("tar: /x: Cannot open: No such file or directory\n{tar}")), "tar: /x: Cannot open: No such file or directory");
        let prep = "__SENTINELA_COLAB_BOOT__=0\n[colab-prep] base\n[colab-prep] cmd\n[colab] celda en curso";
        assert_eq!(causa_en_cola(prep), "celda sin causa legible (llegó a [colab-prep] cmd; sin RC)");
    }

    #[test]
    fn sg95_targets_y_causa_en_cola() {
        use super::{causa_en_cola, targets_de_plan};
        assert_eq!(targets_de_plan(&["build".into()]), vec!["wasm32-unknown-unknown"]);
        assert_eq!(targets_de_plan(&["build".into(), "--target".into(), "wasm32-unknown-unknown".into()]), vec!["wasm32-unknown-unknown"]);
        assert_eq!(targets_de_plan(&["build".into(), "--target=thumbv7em-none-eabi".into(), "--target".into(), "x86_64-unknown-linux-gnu".into()]), vec!["wasm32-unknown-unknown", "thumbv7em-none-eabi", "x86_64-unknown-linux-gnu"]);
        assert_eq!(targets_de_plan(&["build".into(), "--target".into(), "../evil;rm".into()]), vec!["wasm32-unknown-unknown"]);
        let cola = "compiling x\nerror[E0308]: mismatched types\n  --> src/lib.rs:10\nerror: could not compile `replica-wasm`";
        assert_eq!(causa_en_cola(cola), "error: could not compile `replica-wasm`");
        assert_eq!(causa_en_cola("__SENTINELA_COLAB_STALL__=1 sin salida en 240s"), "__SENTINELA_COLAB_STALL__=1 sin salida en 240s");
        assert_eq!(causa_en_cola("linea uno\nlinea dos"), "linea dos");
        assert_eq!(causa_en_cola(""), "sin-salida");
        assert!(!causa_en_cola("error\tcon tabulador").contains('\t'));
    }

    #[test]
    fn v160_detalle_de_error_y_causa_prefiere_error() {
        use super::{causa_en_cola, detalle_de_error};
        let cola = "   Compiling glory-backend v0.1.0\nerror[E0308]: mismatched types\n  --> src/main.rs:10:5\nerror[E0560]: struct `X` has no field named `y`\n  --> src/db.rs:22:9\nwarning: build failed, waiting for other jobs to finish...\nerror: could not compile `glory-backend` (bin \"glory-backend\") due to 6 previous errors\n";
        assert_eq!(detalle_de_error(cola, 12), vec![
            "error[E0308]: mismatched types", "--> src/main.rs:10:5",
            "error[E0560]: struct `X` has no field named `y`", "--> src/db.rs:22:9",
            "error: could not compile `glory-backend` (bin \"glory-backend\") due to 6 previous errors",
        ]);
        assert_eq!(detalle_de_error(cola, 2).len(), 2);
        assert!(detalle_de_error("todo bien\nsin errores", 12).is_empty());
        assert_eq!(causa_en_cola(cola), "error: could not compile `glory-backend` (bin \"glory-backend\") due to 6 previous errors");
        assert_eq!(causa_en_cola("warning: build failed, waiting for other jobs to finish..."), "warning: build failed, waiting for other jobs to finish...");
    }

    #[test]
    fn sg228_causa_prefiere_error_y_usa_diagnostico_colab() {
        use super::causa_en_cola;
        let cola = "error[E0308]: mismatched types\n  --> src/main.rs:10:5\nwarning: build failed, waiting for other jobs to finish...\n";
        assert_eq!(causa_en_cola(cola), "error[E0308]: mismatched types");
        let solo_flecha = "warning: unused variable: `x`\n  --> src/lib.rs:3:9\nwarning: build failed, waiting for other jobs to finish...\n";
        assert_eq!(causa_en_cola(solo_flecha), "--> src/lib.rs:3:9");
        let sin_rc = "__SENTINELA_COLAB_BOOT__=3\n__SENTINELA_COLAB_UPLOAD_S__=40\n[colab] Session READY.\ncolab: error: sin RC tras reconexión de websocket\n__SENTINELA_COLAB_GLIBC__=glibc 2.39\n";
        assert_eq!(causa_en_cola(sin_rc), "colab: error: sin RC tras reconexión de websocket");
        assert_eq!(causa_en_cola("[colab] Session READY.\ncolab: error: sesión caída sin RC\n"), "colab: error: sesión caída sin RC");
        let agotado = "colab: tiempo agotado tras 600s (sin reintento)\n__SENTINELA_COLAB_TIMEOUT__=1\n__SENTINELA_COLAB_RC__=124\n";
        assert_eq!(causa_en_cola(agotado), "colab: tiempo agotado tras 600s (sin reintento)");
        let con_error = "error[E0433]: failed to resolve\ncolab: error: sin RC tras reconexión de websocket\n";
        assert_eq!(causa_en_cola(con_error), "error[E0433]: failed to resolve");
        let solo_marcas = "[colab] Session READY.\n__SENTINELA_COLAB_BOOT__=3\n__SENTINELA_COLAB_UPLOAD_S__=40\n";
        assert_eq!(causa_en_cola(solo_marcas), "celda sin RC tras arranque 3 s, subida 40 s");
        assert_eq!(causa_en_cola("[colab] Session READY.\n__SENTINELA_COLAB_SHA__=abc\n"), "celda sin causa legible (solo marcadores de arranque)");
    }

    #[test]
    fn sg229_resultado_intento_pool_lleva_rc_y_motivo() {
        use super::{resultado_intento_pool, TrasPool};
        assert_eq!(resultado_intento_pool(&TrasPool::Entregado), "ok");
        assert_eq!(resultado_intento_pool(&TrasPool::CaerALa66("infra: VM caída".into())), "sin-binario:infra: VM caída");
        let fallo = TrasPool::FalloDeCodigo { rc: 101, detalle: "warning: build failed, waiting for other jobs to finish...\n  --> src/main.rs:10:5\nerror[E0308]: mismatched types".into() };
        assert_eq!(resultado_intento_pool(&fallo), "error:101:error[E0308]: mismatched types");
    }

    #[test]
    fn sg229_omision_por_glibc_deja_fila_con_motivo() {
        let dir = crate::ruta::dentro(&std::env::temp_dir(), format!("sentinela-frio-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(std::fs::create_dir_all(&dir).is_ok());
        let texto = crate::overflow::estado::con_config_en(&dir, || {
            assert!(!super::decidir_frio_colab("replica-sonido", "dev66", Some((2, 39)), Some((2, 35))), "2.39 en la VM y 2.35 en la 66 deniega");
            assert!(super::decidir_frio_colab("replica-sonido", "dev66", Some((2, 35)), Some((2, 35))), "la misma glibc permite");
            std::fs::read_to_string(dir.join("overflow.log")).unwrap_or_default()
        });
        let filas: Vec<Vec<&str>> = texto.lines().map(|l| l.split('\t').collect()).collect();
        assert_eq!(filas.len(), 1, "solo la denegación deja fila: {texto}");
        assert_eq!((filas[0][1], filas[0][2]), ("precompilar", "replica-sonido"));
        assert!(filas[0][4].starts_with("omitido:glibc: ") && filas[0][4].contains("2.39") && filas[0][4].contains("2.35"), "{:?}", filas[0][4]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn el_candidato_colab_exige_build_unico_con_binario() {
        use super::binario_colab_candidato;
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
    fn sg229_frio_sin_candidato_deja_fila_omitido() {
        use super::frio_al_pool;
        let dir = crate::ruta::dentro(&std::env::temp_dir(), format!("sentinela-frio-pool-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(std::fs::create_dir_all(&dir).is_ok());
        let texto = crate::overflow::estado::con_config_en(&dir, || {
            assert!(!frio_al_pool("replica-sonido", true, false, || panic!("sin candidato no consulta la puerta")));
            assert!(frio_al_pool("replica-sonido", true, true, || true));
            assert!(!frio_al_pool("replica-sonido", false, true, || panic!("caliente no consulta la puerta")));
            std::fs::read_to_string(dir.join("overflow.log")).unwrap_or_default()
        });
        let filas: Vec<Vec<&str>> = texto.lines().map(|l| l.split('\t').collect()).collect();
        assert_eq!(filas.len(), 1, "solo el frío sin candidato deja fila: {texto}");
        assert_eq!((filas[0][1], filas[0][2], filas[0][4]), ("precompilar", "replica-sonido", "omitido:sin-candidato"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
