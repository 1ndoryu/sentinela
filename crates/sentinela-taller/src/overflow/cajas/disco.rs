//! V206: script de `preflight` de las cajas (Freestyle e Instabox).

use crate::cita::cita;
use crate::taller::TrabajadorOverflow;

/// V206: script de `preflight` de una caja. Ademas de crear los directorios y podar lo que lleva
/// mas de 7 dias sin usarse, si el disco sigue por debajo de `min_libre_gb + 2` borra lo mas
/// antiguo de lo reextraible (`workspace_dir`, `target_dir`, `registry/src`, `git/checkouts`):
/// en las cajas el `target` reciente llenaba el disco y todo despacho moria aqui.
pub(super) fn script_preflight(w: &TrabajadorOverflow) -> String {
    let ws = cita(&w.workspace_dir);
    let tg = cita(&w.target_dir);
    let tmp = cita(&w.tmp_dir);
    let base_cargo = w.cargo_home.trim_end_matches('/');
    let reg = cita(&format!("{base_cargo}/registry/src"));
    let git = cita(&format!("{base_cargo}/git/checkouts"));
    let objetivo = w.min_libre_gb + 2;
    format!(
        "mkdir -p {ws} {tg}; \
         find {tg} -mindepth 1 -maxdepth 1 -mtime +7 -exec rm -rf {{}} + 2>/dev/null; \
         find {ws} -mindepth 1 -maxdepth 1 -mtime +7 -exec rm -rf {{}} + 2>/dev/null; \
         libre() {{ df -BG --output=avail {tmp} | tail -1 | tr -dc '0-9'; }}; \
         podar() {{ local d=\"$1\" t=\"$2\" n=0 l v; while [ \"$n\" -lt \"$t\" ]; do \
         l=$(libre); [ -n \"$l\" ] && [ \"$l\" -lt {objetivo} ] || break; \
         v=$(ls -1dt \"$d\"/* 2>/dev/null | tail -1); [ -n \"$v\" ] || break; \
         rm -rf -- \"$v\" 2>/dev/null; n=$((n+1)); done; }}; \
         podar {ws} 8; podar {tg} 12; podar {reg} 6; podar {git} 6; \
         df -BG --output=avail {tmp} | tail -1"
    )
}

#[cfg(test)]
mod pruebas {
    use super::script_preflight;
    use super::super::extraer_disponible;

    #[test]
    fn v206_preflight_poda_lo_reextraible_si_falta_disco() {
        let w = crate::taller::TrabajadorOverflow {
            id: "freestyle-1".into(), tipo: "freestyle".into(),
            workspace_dir: "/home/ubuntu/ws".into(), target_dir: "/home/ubuntu/targets".into(),
            cargo_home: "/home/ubuntu/.cargo".into(), tmp_dir: "/tmp".into(), min_libre_gb: 2, ..Default::default()
        };
        let s = script_preflight(&w);
        assert!(s.contains("find '/home/ubuntu/targets' -mindepth 1 -maxdepth 1 -mtime +7"), "{s}");
        assert!(s.contains("find '/home/ubuntu/ws' -mindepth 1 -maxdepth 1 -mtime +7"), "{s}");
        assert!(s.contains("podar '/home/ubuntu/ws' 8; podar '/home/ubuntu/targets' 12; podar '/home/ubuntu/.cargo/registry/src' 6; podar '/home/ubuntu/.cargo/git/checkouts' 6;"), "{s}");
        assert!(s.contains("[ \"$l\" -lt 4 ]"), "{s}");
        assert!(s.ends_with("df -BG --output=avail '/tmp' | tail -1"), "{s}");
    }

    #[cfg(unix)]
    #[test]
    fn v206_preflight_borra_lo_mas_antiguo_hasta_llegar_al_objetivo() {
        use std::os::unix::fs::PermissionsExt;
        use std::process::Command;
        let base = std::env::temp_dir().join(format!("sentinela-v206-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let ws = base.join("ws"); let tg = base.join("tg"); let cargo = base.join("cargo");
        let tmp = base.join("tmp"); let bin = base.join("bin");
        for d in [&ws, &tg, &cargo.join("registry/src"), &cargo.join("git/checkouts"), &tmp, &bin] {
            std::fs::create_dir_all(d).expect("dir");
        }
        for d in ["viejo", "reciente"] { std::fs::create_dir_all(ws.join(d)).expect("ws"); }
        for d in ["viejo", "medio"] { std::fs::create_dir_all(tg.join(d)).expect("tg"); }
        std::fs::create_dir_all(cargo.join("registry/src/reg")).expect("reg");
        std::fs::create_dir_all(cargo.join("git/checkouts/dep")).expect("dep");
        for p in [ws.join("viejo"), tg.join("viejo")] {
            let ok = Command::new("touch").args(["-d", "10 days ago"]).arg(&p).status().map(|s| s.success()).unwrap_or(false);
            assert!(ok, "touch -d");
        }
        let contador = base.join("df-contador");
        let df = bin.join("df");
        std::fs::write(&df, "#!/bin/sh\nn=$(cat \"$DF_CONTADOR\" 2>/dev/null || echo 0)\nn=$((n+1))\necho \"$n\" > \"$DF_CONTADOR\"\nif [ \"$n\" -le 1 ]; then echo 1G; else echo 9G; fi\n").expect("df");
        std::fs::set_permissions(&df, std::fs::Permissions::from_mode(0o755)).expect("perm");
        let w = crate::taller::TrabajadorOverflow {
            id: "freestyle-1".into(), tipo: "freestyle".into(),
            workspace_dir: ws.to_string_lossy().into_owned(), target_dir: tg.to_string_lossy().into_owned(),
            cargo_home: cargo.to_string_lossy().into_owned(), tmp_dir: tmp.to_string_lossy().into_owned(),
            min_libre_gb: 2, ..Default::default()
        };
        let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap_or_default());
        let out = Command::new("bash").args(["-c", &script_preflight(&w)])
            .env("PATH", path).env("DF_CONTADOR", &contador).output().expect("bash");
        let texto = String::from_utf8_lossy(&out.stdout);
        assert_eq!(extraer_disponible(&texto), Some(9), "salida: {texto:?} err: {:?}", String::from_utf8_lossy(&out.stderr));
        assert!(!ws.join("viejo").exists(), "find poda ws/viejo");
        assert!(!tg.join("viejo").exists(), "find poda tg/viejo");
        assert!(!ws.join("reciente").exists(), "podar borra lo mas antiguo de ws");
        assert!(tg.join("medio").exists(), "con 9G ya no toca target");
        assert!(cargo.join("registry/src/reg").exists(), "ni cargo");
        let _ = std::fs::remove_dir_all(&base);
    }
}
