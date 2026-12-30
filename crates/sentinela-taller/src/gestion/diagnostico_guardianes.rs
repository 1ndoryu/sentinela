/*! `sentinela doctor`: piezas de la guardia frente a lo que escribiría este binario (SG-217).

[por que aqui] El doctor ya mira config, cola y sesiones; si el binario nuevo cambia una plantilla
(hooks globales, plugin de OpenCode, hooks de Claude/Codex/Antigravity) y la pieza instalada sigue
con la vieja, el doctor lo dice en vez de que el fallo aparezca meses después. */

use super::diagnostico::Comprobacion;
use sentinela_base::guardia::{revisar_guardianes, EstadoGuardian};

/// Falla si alguna pieza instalada quedó desactualizada frente a lo que escribiría este binario.
pub(super) fn comprobar_guardianes() -> Comprobacion {
    let piezas = revisar_guardianes();
    let desactualizadas: Vec<&str> = piezas
        .iter()
        .filter(|p| p.estado == EstadoGuardian::Desactualizada)
        .map(|p| p.nombre)
        .collect();
    if desactualizadas.is_empty() {
        let al_dia = piezas.iter().filter(|p| p.estado == EstadoGuardian::AlDia).count();
        return Comprobacion {
            nombre: "guardianes".to_owned(),
            ok: true,
            detalle: format!("{al_dia} pieza(s) al día"),
        };
    }
    Comprobacion {
        nombre: "guardianes".to_owned(),
        ok: false,
        detalle: format!(
            "desactualizadas: {} (repara: sentinela self-install o `sentinela guardia verificar`)",
            desactualizadas.join(", ")
        ),
    }
}
