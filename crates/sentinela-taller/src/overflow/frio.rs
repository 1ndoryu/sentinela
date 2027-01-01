//! SG-229: el precompilado frío en Colab, fuera de `ciclo/preparar.rs` (que pasaba de 450 líneas
//! efectivas): candidato, descarga del binario, intento en el pool y su fila en `overflow.log`.

use std::path::Path;
use std::time::Instant;

use crate::contexto::Contexto;
use crate::ficha::{Argv, Ficha};
use crate::{cita, comandos, transporte};

use super::preparacion::{TrasPool, resultado_intento_pool, tras_pool};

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
    use super::*;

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
    fn sg229_frio_sin_candidato_deja_fila_omitido() {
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
