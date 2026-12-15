/*! `sentinela artefactos`: un proyecto que empotra el artefacto compilado de OTRO.

[por que existe] `MN-Escritorio` mete el `frontend/dist` de `MN-Inmobiliaria` dentro de su `.exe`.
Nada lo declaraba, así que cambiar el front dejaba el `.exe` viejo sin que nadie avisara. No hay
`.exe` viejo *silencioso* (`tauri-build` emite `rerun-if-changed` del front y cargo lo respeta);
lo que se vigila es **olvidarse de recompilar**.

[por que sin sello en disco] Un sello hay que escribirlo justo cuando se olvida lo demás. Se
comparan hechos que ya existen, todo lectura:
  1. mtime del consumido contra mtime del producto, los dos en el taller: misma máquina, sin desfase de
     reloj. Del consumido se toma el archivo MÁS NUEVO del árbol, no el directorio: Vite reescribe
     `index.html` en su sitio y no toca el mtime de `dist/` (medido: 19,6 h de desfase), así que un
     `stat` del directorio diría «al día» justo en el caso que esto existe para evitar.
  2. sha256 del producto contra el de la copia instalada en el portátil: exacto y cruza máquinas sin
     fiarse de relojes.

[por que una sola sonda por proyecto] Cada `ssh` son ~2,7 s de mano y claves: los cuatro datos
existen/está/mtime/hash caben en un viaje, y el veredicto se calcula en el portátil sin red. */

use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::cita::cita;
use crate::contexto::Contexto;
use crate::ficha::{ConsumoArtefacto, Ficha};
use crate::transporte;

/// Veredictos posibles. `al-dia` no es aviso: en el informe del doctor sería ruido, aquí se ve.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Veredicto { AlDia, Desactualizado, SinProducto, SinInstalar, InstaladoDistinto, SinDato }

impl Veredicto {
    pub fn como_texto(self) -> &'static str {
        match self {
            Veredicto::AlDia => "al-dia",
            Veredicto::Desactualizado => "desactualizado",
            Veredicto::SinProducto => "sin-producto",
            Veredicto::SinInstalar => "sin-instalar",
            Veredicto::InstaladoDistinto => "instalado-distinto",
            Veredicto::SinDato => "sin-dato",
        }
    }

    /// ¿Pide actuar? `sin-dato` no es culpa del proyecto (el taller puede estar caída).
    pub fn exige_accion(self) -> bool { !matches!(self, Veredicto::AlDia | Veredicto::SinDato) }
}

/// Un artefacto consumido y su juicio.
#[derive(Debug, Clone, Serialize)]
pub struct Aviso {
    pub proyecto: String,
    pub consumido: String,
    pub veredicto: Veredicto,
    pub detalle: String,
}

/// Los hechos medidos, tal como llegan de la sonda.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Hechos {
    /// mtime (segundos) del archivo más nuevo del árbol consumido; `None` si no existe.
    pub consumido_en: Option<i64>,
    /// mtime del producto compilado; `None` si no existe.
    pub producto_en: Option<i64>,
    pub hash_producto: Option<String>,
    pub tiene_instalado: bool,
    pub hash_instalado: Option<String>,
    /// Motivo por el que la sonda no se pudo hacer: manda sobre todo lo demás.
    pub error: Option<String>,
}

/// Juicio a partir de hechos ya medidos. Puro: las pruebas lo fijan sin `ssh`.
pub fn veredicto(h: &Hechos) -> (Veredicto, String) {
    if let Some(motivo) = &h.error { return (Veredicto::SinDato, motivo.clone()); }
    let Some(consumido) = h.consumido_en else {
        return (Veredicto::SinDato, "no existe lo consumido en el taller (¿falta compilar ese proyecto?)".to_owned());
    };
    let Some(producto) = h.producto_en else {
        return (Veredicto::SinProducto, "el producto no está compilado".to_owned());
    };
    if producto < consumido {
        return (Veredicto::Desactualizado, format!("producto {} < consumido {}", fecha(producto), fecha(consumido)));
    }
    if !h.tiene_instalado {
        return (Veredicto::SinInstalar, "hay producto compilado pero no copia instalada".to_owned());
    }
    if let (Some(compilado), Some(instalado)) = (&h.hash_producto, &h.hash_instalado) {
        if compilado != instalado {
            return (Veredicto::InstaladoDistinto, format!(
                "instalado {} != compilado {}", recorte(instalado), recorte(compilado)));
        }
    }
    (Veredicto::AlDia, format!("producto {}, consumido {}", fecha(producto), fecha(consumido)))
}

/// Los 12 primeros caracteres de un hash: basta para ver el desacuerdo en una línea.
fn recorte(hash: &str) -> String { hash.chars().take(12).collect() }

/// Segundos epoch → `YYYY-MM-DD HH:MM:SS` en UTC, sin crate de fechas.
pub fn fecha(segundos: i64) -> String {
    let dias = segundos.div_euclid(86_400);
    let resto = segundos.rem_euclid(86_400);
    let (a, m, d) = civil_de_dias(dias);
    format!("{a:04}-{m:02}-{d:02} {:02}:{:02}:{:02}", resto / 3600, (resto % 3600) / 60, resto % 60)
}

/// Días desde 1970 → (año, mes, día). Algoritmo civil_from_days de Howard Hinnant.
fn civil_de_dias(dias: i64) -> (i64, u32, u32) {
    let z = dias + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// Un viaje al taller que mide los cuatro hechos de un artefacto.
///
/// [`find -printf '%T@'`] es GNU find (el taller es Linux); del árbol interesa el archivo más nuevo.
pub fn sonda(consumido: &str, producto: &str) -> String {
    let c = cita(consumido);
    let p = cita(producto);
    format!(
        "if [ -e {c} ]; then echo \"consumido=$(find {c} -type f -printf '%T@\\n' 2>/dev/null | sort -n | tail -1 | cut -d. -f1)\"; \
         else echo consumido=; fi; \
         if [ -f {p} ]; then echo \"producto=$(stat -c %Y {p})\"; echo \"hash=$(sha256sum {p} | cut -d' ' -f1)\"; \
         else echo producto=; echo hash=; fi"
    )
}

/// Interpreta la salida `clave=valor` de [`sonda`].
pub fn leer_hechos(salida: &str, tiene_instalado: bool, hash_instalado: Option<String>) -> Hechos {
    let mut numeros = std::collections::BTreeMap::new();
    for linea in salida.lines() {
        if let Some((clave, valor)) = linea.split_once('=') {
            numeros.insert(clave.trim().to_owned(), valor.trim().to_owned());
        }
    }
    let numero = |clave: &str| numeros.get(clave).filter(|v| !v.is_empty()).and_then(|v| v.parse::<i64>().ok());
    let texto = |clave: &str| numeros.get(clave).filter(|v| !v.is_empty()).cloned();
    Hechos {
        consumido_en: numero("consumido"),
        producto_en: numero("producto"),
        hash_producto: texto("hash"),
        tiene_instalado,
        hash_instalado,
        error: None,
    }
}

/// ¿Es una ruta relativa que no se escapa del proyecto?
///
/// [por que se rechaza cualquier `..`, también el que no se sale] `ruta` y `producto` se resuelven
/// contra el `dirRemotoBase` y el target del taller: normalizar `a/../b` a `b` antes de mirar dejaría
/// pasar `../otro/dist` como si estuviera dentro.
pub fn relativa_dentro(valor: &str) -> bool {
    let valor = valor.trim();
    if valor.is_empty() { return false; }
    if es_absoluta(valor) { return false; }
    let ruta = Path::new(valor);
    let mut componentes = ruta.components();
    matches!(componentes.next(), Some(std::path::Component::Normal(_)))
        && componentes.all(|c| matches!(c, std::path::Component::Normal(_) | std::path::Component::CurDir))
}

/// Ruta absoluta en Windows o en Linux.
///
/// [por que no `Path::is_absolute`] Las pruebas y el análisis corren en el taller (Linux), donde
/// `C:/apps/x.exe` no es absoluta; la ficha la escribe el portátil, donde sí lo es. La forma se
/// valida por texto para que el veredicto no cambie según la máquina que la mire.
pub fn es_absoluta(valor: &str) -> bool {
    let v = valor.trim();
    v.starts_with('/') || v.starts_with(r"\\")
        || v.chars().nth(1) == Some(':') && v.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
}

/// Revisa la forma del bloque `consumeArtefacto` de una ficha. Devuelve el motivo si falla.
pub fn validar(ficha: &Ficha, a: &ConsumoArtefacto) -> Result<(), String> {
    if a.proyecto.trim().is_empty() || a.proyecto == ficha.id {
        return Err(format!("registro: '{}' consumeArtefacto.proyecto debe ser el id de otro proyecto", ficha.id));
    }
    let opt = |o: &Option<String>, k: &str, dentro: bool| -> Result<(), String> {
        let Some(v) = o.as_deref() else {
            return if dentro { Err(format!("registro: '{}' consumeArtefacto.{k} falta", ficha.id)) } else { Ok(()) };
        };
        if dentro && !relativa_dentro(v) {
            return Err(format!("registro: '{}' consumeArtefacto.{k} debe ser una ruta relativa dentro del proyecto", ficha.id));
        }
        if !dentro && !es_absoluta(v) {
            return Err(format!("registro: '{}' consumeArtefacto.{k} debe ser ruta absoluta", ficha.id));
        }
        Ok(())
    };
    opt(&a.ruta, "ruta", true)?;
    opt(&a.producto, "producto", true)?;
    opt(&a.instalado, "instalado", false)?;
    Ok(())
}

/// Rutas del taller de un consumo: lo consumido y el producto compilado.
pub fn rutas(ctx: &Contexto, ficha: &Ficha, a: &ConsumoArtefacto) -> (String, String) {
    let base = ctx.ajustes.dir_remoto.trim_end_matches('/');
    let consumido = format!("{base}/{}/{}", a.proyecto, a.ruta.as_deref().unwrap_or_default().trim_end_matches('/'));
    let target = ctx.rutas(ficha, &ctx.rama(ficha)).target;
    let producto = format!("{}/{}", target.trim_end_matches('/'), a.producto.as_deref().unwrap_or_default());
    (consumido, producto)
}

/// `sentinela artefactos`: todos los veredictos, también los `al-dia`.
pub fn ejecutar(ctx: &Contexto, json: bool) -> (i32, String) {
    let (lineas, codigo) = informar(ctx, json);
    (codigo, lineas)
}

/// Un aviso por proyecto con `consumeArtefacto`, y el código: 2 si alguno exige actuar.
pub fn informar(ctx: &Contexto, json: bool) -> (String, i32) {
    let avisos = revisar(ctx);
    let codigo = if avisos.iter().any(|a| a.veredicto.exige_accion()) { 2 } else { 0 };
    if json {
        let texto = serde_json::to_string_pretty(&avisos).unwrap_or_else(|_| "[]".to_owned());
        return (texto, codigo);
    }
    if avisos.is_empty() {
        return ("artefactos: ninguna entrada declara `consumeArtefacto`".to_owned(), codigo);
    }
    let mut lineas = Vec::new();
    for a in avisos {
        lineas.push(format!("{:<18} {} <- {}", a.veredicto.como_texto(), a.proyecto, a.consumido));
        lineas.push(format!("{:<18} {}", "", a.detalle));
    }
    (lineas.join("\n"), codigo)
}

/// Recorre las fichas y sondea las que consumen un artefacto. Fallo suave: un registro ilegible
/// de una entrada es `sin-dato`, nunca un `panic` (el doctor no puede caerse por esto).
pub fn revisar(ctx: &Contexto) -> Vec<Aviso> {
    let mut salida = Vec::new();
    let ignorados = crate::gestion::proyectos::ids_ignorados();
    for ficha in &ctx.registro.proyectos {
        if ignorados.contains(&ficha.id) { continue; }
        let Some(a) = &ficha.consume_artefacto else { continue; };
        if ficha.ruta.trim().is_empty() { continue; }
        if let Err(motivo) = validar(ficha, a) {
            salida.push(Aviso {
                proyecto: ficha.id.clone(),
                consumido: format!("{}:{}", a.proyecto, a.ruta.as_deref().unwrap_or("")),
                veredicto: Veredicto::SinDato,
                detalle: motivo,
            });
            continue;
        }
        let (consumido, producto) = rutas(ctx, ficha, a);
        let instalado = a.instalado.as_deref().filter(|s| !s.is_empty()).map(PathBuf::from);
        let tiene_instalado = instalado.as_ref().is_some_and(|p| p.is_file());
        let hash_instalado = instalado.as_ref().filter(|p| p.is_file())
            .and_then(|p| transporte::sha256_local(p).ok());
        let hechos = match transporte::correr(&ctx.ajustes.host, &sonda(&consumido, &producto), &[], &ctx.ajustes) {
            Ok(s) if s.codigo == 0 => leer_hechos(&s.stdout, tiene_instalado, hash_instalado),
            Ok(s) => Hechos { error: Some(format!("la sonda falló en {}: {}", ctx.ajustes.host, s.stderr.trim())), ..Hechos::default() },
            Err(e) => Hechos { error: Some(format!("sin ssh a {}: {e}", ctx.ajustes.host)), ..Hechos::default() },
        };
        let (v, detalle) = veredicto(&hechos);
        salida.push(Aviso {
            proyecto: ficha.id.clone(),
            consumido: format!("{}:{}", a.proyecto, a.ruta.as_deref().unwrap_or("")),
            veredicto: v,
            detalle,
        });
    }
    salida
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// Ficha mínima: el registro real solo exige `id`.
    fn ficha(id: &str) -> Option<Ficha> {
        serde_json::from_str(&format!(r#"{{"id":"{id}"}}"#)).ok()
    }

    #[test]
    fn el_veredicto_cubre_los_seis_casos() {
        let base = Hechos { consumido_en: Some(1000), producto_en: Some(2000), hash_producto: Some("aa".into()), tiene_instalado: true, hash_instalado: Some("aa".into()), error: None };
        assert_eq!(veredicto(&base).0, Veredicto::AlDia);
        assert_eq!(veredicto(&Hechos::default()).0, Veredicto::SinDato);
        let caida = Hechos { error: Some("sin ssh".into()), ..base.clone() };
        assert_eq!(veredicto(&caida), (Veredicto::SinDato, "sin ssh".to_owned()));
        assert_eq!(veredicto(&Hechos { consumido_en: Some(1), producto_en: None, ..Hechos::default() }).0, Veredicto::SinProducto);
        assert_eq!(veredicto(&Hechos { producto_en: Some(1), ..base.clone() }).0, Veredicto::Desactualizado);
        assert_eq!(veredicto(&Hechos { tiene_instalado: false, ..base.clone() }).0, Veredicto::SinInstalar);
        assert_eq!(veredicto(&Hechos { hash_instalado: Some("bb".into()), ..base }).0, Veredicto::InstaladoDistinto);
    }

    #[test]
    fn solo_lo_que_exige_actuar_sale_con_dos() {
        assert!(!Veredicto::AlDia.exige_accion());
        assert!(!Veredicto::SinDato.exige_accion());
        assert!(Veredicto::Desactualizado.exige_accion());
        assert!(Veredicto::InstaladoDistinto.exige_accion());
    }

    #[test]
    fn la_sonda_se_lee_aunque_falten_campos() {
        let h = leer_hechos("consumido=1700000000\nproducto=\nhash=\n", false, None);
        assert_eq!(h.consumido_en, Some(1_700_000_000));
        assert_eq!(h.producto_en, None);
        assert_eq!(veredicto(&h).0, Veredicto::SinProducto);
        let sin = leer_hechos("ruido\notra=cosa\n", false, None);
        assert_eq!(sin, Hechos::default());
    }

    #[test]
    fn la_fecha_es_utc_y_no_se_desplaza() {
        assert_eq!(fecha(0), "1970-01-01 00:00:00");
        assert_eq!(fecha(1_700_000_000), "2023-11-14 22:13:20");
        assert_eq!(fecha(1_709_164_800), "2024-02-29 00:00:00");
    }

    #[test]
    fn una_ruta_que_se_escapa_no_vale() {
        assert!(relativa_dentro("frontend/dist"));
        assert!(relativa_dentro("dist"));
        assert!(!relativa_dentro("../otro/dist"));
        assert!(!relativa_dentro("/absoluta/dist"));
        assert!(!relativa_dentro("C:/apps/x.exe"));
        assert!(!relativa_dentro(".."));
        assert!(!relativa_dentro("  "));
        assert!(!relativa_dentro("a/../../b"));
    }

    #[test]
    fn el_bloque_de_consumo_se_valida_entero() {
        let Some(f) = ficha("app") else { return; };
        let ok = ConsumoArtefacto { proyecto: "web".into(), ruta: Some("frontend/dist".into()), producto: Some("x/y.exe".into()), instalado: Some("C:/apps/y.exe".into()) };
        assert!(validar(&f, &ok).is_ok());
        assert!(validar(&f, &ConsumoArtefacto { proyecto: "app".into(), ..ok.clone() }).is_err());
        assert!(validar(&f, &ConsumoArtefacto { ruta: Some("../x".into()), ..ok.clone() }).is_err());
        assert!(validar(&f, &ConsumoArtefacto { instalado: Some("relativo.exe".into()), ..ok.clone() }).is_err());
        // Ruta con barras invertidas: la ficha la escribe el portátil y se valida por texto.
        assert!(validar(&f, &ConsumoArtefacto { instalado: Some(r"C:\apps\y.exe".into()), ..ok.clone() }).is_ok());
        assert!(validar(&f, &ConsumoArtefacto { producto: None, ..ok }).is_err());
    }
}
