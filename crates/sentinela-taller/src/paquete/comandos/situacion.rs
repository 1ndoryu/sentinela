//! V191: órdenes de situación de un proyecto (sesiones vivas y dueños de los puertos) en una sola ssh.
//!
//! [por que aquí y no en `comandos.rs`] Ese archivo está en el tope de `archivo-enorme`; estas
//! órdenes se reexportan desde `comandos` para que los llamadores no cambien.

use crate::cita::cita;

use super::sesion_tmux;

/// ¿Está viva alguna de estas sesiones? Una línea con el nombre por cada una.
pub fn orden_sesiones_vivas(sesiones: &[String]) -> String {
    sesiones.iter()
        .map(|s| format!("if tmux has-session -t {} 2>/dev/null; then echo {}; fi", cita(s), cita(s)))
        .collect::<Vec<_>>().join("; ")
}

/// Dueño de cada puerto: `<puerto> <nuestro|ajeno|libre> <pid|-> <cmd>`.
///
/// [por que subir por el árbol de procesos] `ss` solo nombra al oyente: un puerto ocupado por otro
/// proceso daría «ya-arriba» y el probe respondería con la página ajena.
/// [por que sin pid visible → ajeno] Un oyente de otro usuario no se puede demostrar nuestro.
pub fn orden_duenos(proyecto: &str, puertos: &[u16], dir_remoto: &str) -> String {
    // sentinela-ok(shell-interpolado): cada dato va por `cita`; el texto es el programa, no un dato suelto.
    format!("bash -c {}", cita(&script_duenos(proyecto, puertos, dir_remoto)))
}

/// V191: marca que separa las sesiones vivas de los dueños en la salida de [`orden_situacion`].
pub const MARCA_DUENOS: &str = "__sentinela_duenos__";

/// V191: sesiones vivas y dueños de los puertos en UNA ssh: `status` hacía dos por proyecto y cada
/// ssh del portátil cuesta ~1,2–1,5 s. Las sesiones van antes de `MARCA_DUENOS` y los dueños después.
pub fn orden_situacion(proyecto: &str, sesiones: &[String], puertos: &[u16], dir_remoto: &str) -> String {
    let script = format!("{}\necho {MARCA_DUENOS}\n{}", orden_sesiones_vivas(sesiones), script_duenos(proyecto, puertos, dir_remoto));
    // sentinela-ok(shell-interpolado): cada dato va por `cita`; el texto es el programa, no un dato suelto.
    format!("bash -c {}", cita(&script))
}

/// V196: un proyecto de la orden por lotes de `status` (sesiones, puertos, réplica y sondas).
pub struct ItemSituacion {
    pub proyecto: String,
    pub sesiones: Vec<String>,
    pub puertos: Vec<u16>,
    pub dir_remoto: String,
    /// V196: sondas que corren en el taller dentro del lote: (puerto, ruta, marcador). Vacío si
    /// el proyecto no tiene puertos o su túnel está vivo (esas se sondean en el portátil).
    pub sondas: Vec<(u16, String, Option<String>)>,
}

/// V196: marca que separa los dueños de las sondas de un proyecto en la salida del lote.
pub const MARCA_SONDAS: &str = "__sentinela_sondas__";

/// V196: prefijo de la marca que abre el bloque de cada proyecto en la salida del lote.
pub const PREFIJO_MARCA: &str = "__sentinela_proyecto_";

/// V196: marca del proyecto `indice` en la salida de [`script_situacion_lote`].
pub fn marca_lote(indice: usize) -> String {
    format!("{PREFIJO_MARCA}{indice}__")
}

/// V196: sesiones vivas, dueños o `existe` de todos los proyectos en UN script para `bash -s`.
///
/// [por que un lote] El `status` global hacía una ssh por proyecto (19): a ~2 s cada una y en
/// tandas de 8 sumaban ~16 s; un solo script con todos los bloques cuesta una ssh (~2–4 s).
pub fn script_situacion_lote(items: &[ItemSituacion]) -> String {
    let mut lineas = Vec::new();
    for (i, it) in items.iter().enumerate() {
        lineas.push(format!("echo {}", marca_lote(i)));
        if it.puertos.is_empty() {
            lineas.push(format!("if test -e {}; then echo si; else echo no; fi", cita(&it.dir_remoto)));
        } else {
            lineas.push(orden_sesiones_vivas(&it.sesiones));
            lineas.push(format!("echo {MARCA_DUENOS}"));
            lineas.push(script_duenos(&it.proyecto, &it.puertos, &it.dir_remoto));
        }
        // V196: el curl de la sonda va en la misma ssh (un ssh por sonda costaba ~4 s).
        if !it.sondas.is_empty() {
            lineas.push(format!("echo {MARCA_SONDAS}"));
            for (p, ruta, marcador) in &it.sondas {
                lineas.push(format!("echo {p}=$({})", super::orden_sonda(*p, ruta, marcador.as_deref())));
            }
        }
    }
    lineas.join("\n")
}

/// Cuerpo bash de los dueños (sin el `bash -c` que lo envuelve): lo comparten `orden_duenos` y `orden_situacion`.
fn script_duenos(proyecto: &str, puertos: &[u16], dir_remoto: &str) -> String {
    let mut lineas = vec![
        "dueno() {".to_owned(),
        "  p=$1; s=$2; dir=$3".to_owned(),
        "  linea=$(ss -ltnpH | grep -m1 \":$p \")".to_owned(),
        "  [ -z \"$linea\" ] && { echo \"$p libre - -\"; return; }".to_owned(),
        "  pid=$(echo \"$linea\" | grep -o \"pid=[0-9]*\" | cut -d= -f2)".to_owned(),
        "  [ -z \"$pid\" ] && { echo \"$p ajeno - (pid no visible)\"; return; }".to_owned(),
        "  cmd=$(tr \"\\0\" \" \" < /proc/$pid/cmdline 2>/dev/null | cut -c1-160)".to_owned(),
        "  pane=$(tmux display-message -p -t \"$s\" \"#{pane_pid}\" 2>/dev/null)".to_owned(),
        "  est=ajeno; x=$pid".to_owned(),
        "  while [ -n \"$x\" ] && [ \"$x\" -gt 1 ]; do".to_owned(),
        "    [ \"$x\" = \"$pane\" ] && { est=nuestro; break; }".to_owned(),
        "    x=$(sed \"s/.*) //\" /proc/$x/stat 2>/dev/null | cut -d\" \" -f2)".to_owned(),
        "  done".to_owned(),
        "  case \"$(readlink /proc/$pid/cwd 2>/dev/null)/ $cmd\" in *\"$dir\"/*) est=nuestro;; esac".to_owned(),
        "  echo \"$p $est $pid ${cmd:-(sin cmdline)}\"".to_owned(),
        "}".to_owned(),
    ];
    for p in puertos {
        lineas.push(format!("dueno {p} {} {}", cita(&sesion_tmux(proyecto, *p)), cita(dir_remoto)));
    }
    lineas.join("\n")
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn v191_orden_situacion_junta_sesiones_y_duenos_tras_la_marca() {
        let sesiones = vec!["sentinela-lowAn-3110".to_owned()];
        let orden = orden_situacion("lowAn", &sesiones, &[3110], "$HOME/taller/lowAn");
        assert!(orden.starts_with("bash -c "), "{orden}");
        let marca = format!("echo {}", MARCA_DUENOS);
        assert!(orden.contains(&marca), "{orden}");
        let (antes, despues) = orden.split_once(&marca).unwrap_or(("", ""));
        assert!(antes.contains("tmux has-session -t"), "{antes}");
        assert!(despues.contains("dueno() {") && despues.contains("dueno 3110 "), "{despues}");
        // `orden_duenos` sigue siendo el mismo cuerpo sin sesiones.
        let solo = orden_duenos("lowAn", &[3110], "$HOME/taller/lowAn");
        assert!(solo.starts_with("bash -c ") && !solo.contains(MARCA_DUENOS), "{solo}");
    }

    #[test]
    fn v196_script_lote_marca_cada_proyecto() {
        let items = vec![
            ItemSituacion { proyecto: "lowAn".into(), sesiones: vec!["sentinela-lowAn-3110".into()], puertos: vec![3110], dir_remoto: "$HOME/taller/lowAn".into(), sondas: vec![(3110, "/salud".into(), None)] },
            ItemSituacion { proyecto: "solo".into(), sesiones: vec![], puertos: vec![], dir_remoto: "$HOME/taller/solo".into(), sondas: vec![] },
        ];
        let script = script_situacion_lote(&items);
        assert!(script.contains(&format!("echo {MARCA_SONDAS}")) && script.contains("echo 3110=$(curl "), "{script}");
        assert!(script.contains(&format!("echo {}", marca_lote(0))), "{script}");
        assert!(script.contains(&format!("echo {}", marca_lote(1))), "{script}");
        assert!(script.contains(&format!("echo {MARCA_DUENOS}")) && script.contains("dueno 3110 "), "{script}");
        assert!(script.contains("if test -e ") && script.contains("then echo si; else echo no; fi"), "{script}");
    }
}
