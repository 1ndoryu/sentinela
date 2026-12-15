# Roadmap — sentinela

Binario único que sustituye a `workspace-manager` + `glory-sentinel` + `varsense`. Corte hecho
el 2026-12-14 por decisión de la usuaria («haz el corto»): `sentinela` es el gate oficial en
beta y Sentinel/VarSense son legacy sin uso (ver `AGENTS.md` §7 del área).

## Contexto

El plan `area-trabajo/Agente/planes/completados/plan-disco-cola-y-gate-taller-2026-12-02.md`
(`S0`–`S7`, `M1`) se cerró el 2026-12-15; la evidencia está en
`Agente/completados/tareas-2026-12-14.md` y `Agente/completados/tareas-2026-12-15.md`.
El host del taller es la VPS principal (66); la 89 está fuera de servicio.

**Estado del gate (2026-12-15, plan de consolidación cerrado):** `check --all` sobre `sentinela` exit 0
(`rs=166`), `clippy -D warnings` verde, `cargo test --workspace` 370 en verde, binarios instalados en 66 y portátil, `check --todos` 17 proyectos con hallazgos y 0 errores en 15,5 s, guard en `bloqueo`, hooks globales y `PreToolUse` activos. Beta: todo error o falso positivo en uso
real se corrige aquí en la misma tarea.

## Siguiente bloque

- (ninguno)

## Pendientes

- [ ] `SG-3` — **Corregir el hueco de `sentinela close` tras un commit de docs: `cierre.rs` solo mira `HEAD~1..HEAD` cuando ya se hizo push en `main`, y si el último commit solo toca `.md` salta el sello del código.** Un `close` puede pasar en verde sin sello vigente de código aunque la tarea haya cambiado código. Hecho cuando `close` valide el sello vigente del árbol de código cuando hubo commits de código en la tarea, aunque el último commit sea de docs.
- [ ] `SG-1` — **Corregir `sentinela cargo` lanzado dentro de la propia 66: `mutagen::asegurar` busca `C:/Users/<usuario>/bin/mutagen/mutagen.exe` y falla con `os error 2`.** Desde el portátil funciona; en la 66 no debe intentar usar Mutagen. Hecho cuando `sentinela cargo check` ejecutado dentro de la 66 complete sin error.
- [ ] `SG-4` — **Corregir los falsos positivos de `privacidad` en rutas y versiones: la regla `ip` marca como IP una versión de varios números con puntos dentro de una ruta, y la de ruta de usuario no distingue un ejemplo de un dato real.** Evidencia (limpiador-pc, `19AA-6`, 2026-12-15): `data/decisiones.json` tenía una decisión por ruta `…\powershell\modules\sqlserver\<versión>\coreclr` (cuatro números con puntos) y `privacidad` la reportaba como `[ip]`; hubo que sustituirla por una decisión por nombre. Además `ruta-usuario-windows` bloquea datos versionados con la carpeta personal real del portátil (`C:\Users\<usuario>\…`), lo que obligó a inventar una marca propia (`%USERPROFILE%` en `src/reglas/perfil.rs` de limpiador-pc) para guardar rutas del perfil. Hecho cuando: (1) `ip` no marca un número con puntos que va pegado a un separador de ruta o a un prefijo de versión (`\`, `/`, `v`, `@`), con prueba de versión de ruta y de IP real que sigue marcándose; (2) el mensaje de `ruta-usuario-windows` nombra la alternativa (`%USERPROFILE%` o `privacidad:ignorar` en la línea) o existe una regla que admite la marca, documentada en el manual de `privacidad`; `sentinela check --all` en `sentinela` sigue en 0 y binario instalado en la 66 y el portátil.

## Bloqueos

- La VPS 89 está fuera de servicio desde el 2026-12-14; el taller vive en la principal (66).
  No se reabre sin decisión de la usuaria.
- El respaldo de datos de la 89 no se puede hacer (fuera de servicio).

## Planes activos

- (ninguno)

