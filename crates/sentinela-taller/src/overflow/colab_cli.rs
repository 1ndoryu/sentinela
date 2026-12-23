//! Gestión directa del pool de Colab desde la CLI (`colab up|status|stop|limpiar`): las sesiones
//! salen de la config (`[[overflow.trabajadores]]`, SG-71 REV-13) y este archivo vive fuera de
//! `colab.rs` para que el trabajador de overflow no crezca sin límite (regla `archivo-enorme`).

use std::process::Command;

use crate::cita::cita;
use crate::sistema::transporte;
use crate::taller::TrabajadorOverflow;

use super::colab::{ENV_COLAB, SESION_DEFECTO};

/// Sesiones del pool declaradas en la config (`[[overflow.trabajadores]]` con tipo `colab` y
/// `maquina` no vacía), sin duplicados (SG-71 REV-13). Vacío = el llamante decide el fallback.
pub fn sesiones_desde(trabajadores: &[TrabajadorOverflow]) -> Vec<String> {
    let mut sesiones: Vec<String> = Vec::new();
    for w in trabajadores.iter().filter(|w| w.tipo == "colab" && !w.maquina.is_empty()) {
        if !sesiones.contains(&w.maquina) { sesiones.push(w.maquina.clone()); }
    }
    sesiones
}

/// Sesiones del pool según la config viva; `None` si no se pudo leer (SG-71 REV-13).
fn sesiones_config(ajustes: &crate::config::Ajustes) -> Vec<String> {
    crate::taller::leer(ajustes).map(|t| sesiones_desde(&t.overflow.trabajadores)).unwrap_or_default()
}

/// `sentinela colab up|status|stop`: gestión directa de las sesiones del pool en `dev66` (SG-71 REV-13).
pub fn ejecutar_cli(accion: &str) -> i32 {
    let Ok(ajustes) = crate::config::ajustes() else {
        eprintln!("sentinela colab: sin config.toml");
        return 2;
    };
    if !transporte::host_permitido(&ajustes.host, &ajustes.host) {
        eprintln!("sentinela colab: host '{}' no permitido", ajustes.host);
        return 2;
    }
    let orden = match accion {
        "up" => {
            let sesiones = sesiones_config(&ajustes);
            let sesiones = if sesiones.is_empty() { vec![SESION_DEFECTO.to_owned()] } else { sesiones };
            let acciones = sesiones.iter().map(|s| format!("(! colab status -s {s} 2>&1 | grep -qiE 'not found|error' || colab new -s {s} --high-mem)")).collect::<Vec<_>>().join("; ");
            format!(
                "bash -lc {}",
                cita(&format!(
                    "{ENV_COLAB}; mkdir -p \"$HOME/.local/share/sentinela\"; \
                     ( if command -v flock >/dev/null 2>&1; then flock 9; fi; \
                       {acciones} \
                    ) 9>\"$HOME/.local/share/sentinela/colab-crear.lock\"; \
                     date +%s > \"$HOME/.local/share/sentinela/colab-actividad.ts\"; \
                     colab status -s {}; colab usage",
                    sesiones[0]
                ))
            )
        },
        "status" => format!(
            "bash -lc {}",
            cita(&format!(
                "{ENV_COLAB}; test -f \"$HOME/.local/share/python_keyring/keyring_pass.cfg\" && echo 'keyring: ok' || echo 'keyring: falta'; \
                 colab sessions; colab usage"
            ))
        ),
        "stop" => format!("bash -lc {}", cita(&script_detener_taller(&sesiones_stop(&ajustes)))),
        "limpiar" => format!("bash -lc {}", cita(&script_limpiar_huerfanas())),
        _ => {
            eprintln!("sentinela colab: usa up | status | stop | limpiar");
            return 64;
        }
    };
    let mut cmd = ssh_taller(&ajustes.host);
    cmd.arg(&orden);
    let Ok((codigo, cola)) = super::transmitir(cmd) else {
        return transporte::correr_heredando(&ajustes, &orden).unwrap_or(1);
    };
    super::creditos::guardar_colab_si_presente(&cola);
    codigo
}

/// Sesiones a apagar en `colab stop`: las de la config o el pool histórico completo (SG-71 REV-13).
fn sesiones_stop(ajustes: &crate::config::Ajustes) -> Vec<String> {
    let sesiones = sesiones_config(ajustes);
    if sesiones.is_empty() { ["taller-cpu", "taller-cpu-2", "taller-cpu-3", "taller-cpu-4", "taller-cpu-5", "taller-cpu-6"].iter().map(|s| s.to_string()).collect() } else { sesiones }
}

/// SG-41: libera asignaciones Colab activas sin sesión local (`[?]`), p. ej. una huérfana
/// creada al duplicar `taller-cpu`; no toca las sesiones locales de este equipo.
/// SG-47: `colab stop` apaga todas las sesiones del pool (`taller-cpu`..`taller-cpu-6`).
pub(super) fn script_detener_taller(sesiones: &[String]) -> String {
    format!(
        "{ENV_COLAB}; for s in {}; do colab stop -s \"$s\" 2>/dev/null || true; done; \"
         rm -f \"$HOME/.local/share/sentinela/colab-actividad.ts\"; \
         colab usage", sesiones.iter().map(|s| cita(s)).collect::<Vec<_>>().join(" ")
    )
}

pub(super) fn script_limpiar_huerfanas() -> String {
    format!(
        "{ENV_COLAB}; PY=\"$HOME/.local/share/uv/tools/google-colab-cli/bin/python\"; \
         test -x \"$PY\" || {{ echo 'falta python de colab CLI'; exit 1; }}; \
         \"$PY\" -c 'from colab_cli.common import state; l, a = state.sync_sessions(); k = {{s.endpoint for s in l.values()}}; h = [x for x in a if x.endpoint not in k]; [state.client.unassign(x.endpoint) for x in h]; print(\"huerfanas=\" + str(len(h)))'; \
         colab usage 2>/dev/null || true"
    )
}


pub(super) fn ssh_taller(host: &str) -> Command {
    let mut cmd = Command::new(transporte::cliente());
    cmd.args(["-o", "BatchMode=yes", "-o", "ConnectTimeout=20", host]);
    cmd
}
