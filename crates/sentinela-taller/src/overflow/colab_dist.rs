/*! SG-208: lo que el plan de Colab necesita además del tar de código.

[por que un módulo aparte] `colab.rs` arma la plantilla `dev66` y la celda de la VM; aquí viven
las dos piezas que viajan al margen del tar: las variables de `--env` (`plan.env`) y la carpeta
`[build].distFront`, que los ignores sacan del paquete y sin la cual el `include_dir!` del crate
no compila en la VM. */

use crate::cita::cita;
use crate::contexto::Contexto;
use crate::paquete::cargo::Plan;

/// Variables `NOMBRE=valor` de `--env` como `export` para la celda de Colab (nombre ya validado).
pub(super) fn entorno_plan(plan: &Plan) -> String {
    plan.env.iter()
        .filter(|par| crate::paquete::cargo::nombre_de_variable(par))
        .map(|par| {
            let (nombre, valor) = par.split_once('=').unwrap_or((par.as_str(), ""));
            format!("export {nombre}={}; ", cita(valor))
        })
        .collect()
}

/// Carpeta `distFront` de la ficha del proyecto (`[build]`); `None` si no declara una ruta segura.
pub(super) fn dist_front_de(ctx: &Contexto, id: &str) -> Option<String> {
    let ficha = ctx.ficha(id).ok()?;
    let d = ficha.build.as_ref()?.dist_front.as_deref()?.trim().trim_matches('/').to_owned();
    (!d.is_empty() && !d.contains("..")).then_some(d)
}

/// Capa `distFront` que sube `dev66` a `/content/dist-<id>.tar.gz` (solo si la réplica la tiene).
pub(super) fn capa_dist_subida(dir_remoto: &str, dir_local: &str, id: &str, sesion: &str, dist: &str) -> String {
    let id_s = super::estado::sanitiza_segmento(id);
    let ses_lock = super::estado::sanitiza_segmento(sesion);
    let ses = cita(sesion);
    let dir_dist = format!("{dir_local}/{dist}");
    let dist_abs = cita(&format!("{}/{}", dir_remoto.trim_end_matches('/'), dir_dist));
    let dist_rel = cita(&dir_dist);
    format!(
        "DISTTAR=\"/tmp/sentinela-colab-dist-{id_s}_$$.tar.gz\"; if [ -d {dist_abs} ]; then tar -cf - --sort=name --directory={} {dist_rel} | gzip -n > \"$DISTTAR\"; DSHA=$(sha256sum \"$DISTTAR\" | cut -d' ' -f1); echo \"__SENTINELA_COLAB_DIST_SHA__=$DSHA\"; SUBIRD=1; if [ -f \"$BASE/colab-dist-{ses_lock}-{id_s}.sha\" ] && [ \"$(cat \"$BASE/colab-dist-{ses_lock}-{id_s}.sha\")\" = \"$DSHA\" ]; then printf \"!bash -lc 'test -f /content/dist-{id_s}.tar.gz && test -f /content/.sentinela-dist-{id_s}-%s.ok && echo SENTINELA_DIST_OK'\\n\" \"$DSHA\" | timeout -k 5 120 colab exec -s {ses} --timeout 0 2>/dev/null | grep -q SENTINELA_DIST_OK && SUBIRD=0; fi; if [ \"$SUBIRD\" = 1 ]; then if ! colab upload -s {ses} \"$DISTTAR\" /content/dist-{id_s}.tar.gz >/dev/null 2>&1; then crear && colab upload -s {ses} \"$DISTTAR\" /content/dist-{id_s}.tar.gz >/dev/null 2>&1; fi; fi; echo \"$DSHA\" > \"$BASE/colab-dist-{ses_lock}-{id_s}.sha\"; rm -f \"$DISTTAR\"; fi; ",
        cita(dir_remoto)
    )
}

/// Extrae en la VM la capa `distFront` si falta o cambió su sha; va delante del `cargo` de la celda.
pub(super) fn capa_dist_cmd(id: &str, dir_local: &str, dist: &str) -> String {
    let seg = super::estado::sanitiza_segmento(id);
    let dir = dir_local.replace('\'', "");
    format!(
        "echo \"[colab-prep] dist\" >&2; if [ -f /content/dist-{seg}.tar.gz ]; then DSHA_D=$(sha256sum /content/dist-{seg}.tar.gz | cut -d' ' -f1); if [ ! -f \"/content/.sentinela-dist-{seg}-$DSHA_D.ok\" ] || [ ! -d \"/content/ws/{dir}/{dist}\" ]; then rm -rf \"/content/ws/{dir}/{dist}\"; tar -xzf /content/dist-{seg}.tar.gz -C /content/ws && touch \"/content/.sentinela-dist-{seg}-$DSHA_D.ok\"; fi; fi; "
    )
}
