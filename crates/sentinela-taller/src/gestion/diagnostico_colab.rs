//! SG-132/V5: comprobación de sesiones Colab vivas para `doctor`.

use super::diagnostico::Comprobacion;

/// SG-132/SG-207: sesiones Colab dentro del tope `max_activas` (`colab-1..2`) que no existen
/// vivas; Google rechaza más de 2 simultáneas con 412 y SG-131 las salta sin sesión. Las 6
/// declaradas ya no son una exigencia del pool. Aviso en el detalle; fallo solo si no hay
/// ninguna viva o no se pudo listar.
pub(super) fn comprobar_colab_sesiones(ajustes: &crate::config::Ajustes) -> Comprobacion {
    let configuradas = crate::taller::leer(ajustes)
        .map(|t| crate::overflow::colab_cli::sesiones_en_tope(&t.overflow.trabajadores, t.overflow.max_activas))
        .unwrap_or_default();
    let vivas = crate::overflow::colab_cli::nombres_sesiones_vivas(ajustes);
    let (ok, detalle) = match &vivas {
        None => (false, "no se pudo listar `colab sessions` en dev66".to_owned()),
        Some(lista) => {
            let n_vivas = configuradas.iter().filter(|c| lista.contains(c)).count();
            (n_vivas > 0, detalle_sesiones(&configuradas, lista))
        }
    };
    Comprobacion { nombre: "colab_sesiones".into(), ok, detalle }
}

/// SG-132: configuradas sin sesion viva (puro, para su prueba).
fn sesiones_faltantes(configuradas: &[String], vivas: &[String]) -> Vec<String> {
    configuradas.iter().filter(|c| !vivas.contains(c)).cloned().collect()
}

/// V5: el aviso dice que sesiones configuradas no estan vivas, no que falten en la config.
fn detalle_sesiones(configuradas: &[String], vivas: &[String]) -> String {
    let faltan = sesiones_faltantes(configuradas, vivas);
    let n_vivas = configuradas.iter().filter(|c| vivas.contains(c)).count();
    format!("{n_vivas}/{} vivas; sin sesión: {}", configuradas.len(), if faltan.is_empty() { "ninguna".to_owned() } else { faltan.join(", ") })
}

#[cfg(test)]
mod pruebas {
    /// SG-132: faltan las configuradas que no estan vivas; ninguna si estan todas.
    #[test]
    fn sg132_sesiones_faltantes() {
        let cfg = vec!["taller-cpu".to_owned(), "taller-cpu-2".to_owned(), "taller-cpu-3".to_owned()];
        let vivas = vec!["taller-cpu".to_owned(), "taller-cpu-2".to_owned()];
        assert_eq!(super::sesiones_faltantes(&cfg, &vivas), vec!["taller-cpu-3".to_owned()]);
        assert!(super::sesiones_faltantes(&cfg, &cfg).is_empty());
        let detalle = super::detalle_sesiones(&cfg, &vivas);
        assert!(detalle.contains("2/3 vivas"), "{detalle}");
        assert!(detalle.contains("sin sesión: taller-cpu-3"), "{detalle}");
        assert!(!detalle.contains("faltan en config"), "{detalle}");
    }
}
