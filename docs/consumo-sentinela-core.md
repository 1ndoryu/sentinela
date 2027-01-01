# Consumo externo de `sentinela-core`

Guía para usar `sentinela-core` desde otro repositorio sin depender del taller ni de su
configuración.

## Qué pasó

Un consumidor declaró una dependencia por ruta al crate hermano:

```toml
sentinela-core = { path = "../../sentinela/crates/sentinela-core" }
```

En el portátil la ruta existe, pero `sentinela cargo build --release` empaqueta y sube solo el
repositorio del consumidor a Colab. El crate hermano no viaja en ese paquete y el build remoto
falla con un error de ruta inexistente. La solución es vendorizar el crate en
`vendor/sentinela-core`.

## Regla para consumidores externos

1. **No uses una ruta relativa a un repo hermano** (`../../sentinela/...`) como dependencia de
   build. El taller sincroniza el repo del consumidor, no el vecindario completo.
2. **Vendoriza o copia el crate** dentro del consumidor (por ejemplo `vendor/sentinela-core`) y
   apunta la dependencia a esa copia local. Si el consumidor necesita una ruta explícita de
   sincronización, añádela a su configuración de sync/subida; no la asumas implícita.
3. **Mantén el `Cargo.toml` de la copia autónomo:** sin `workspace = true` ni herencia del
   workspace de `sentinela`; versión, edición, `rust-version`, licencia, dependencias y lints
   explícitos. El `crates/sentinela-core/Cargo.toml` de este repo ya cumple esa condición y una
   prueba de regresión (`core_manifiesto_autonomo`) impide volver a heredar del workspace.
4. **Verifica la copia aislada** antes de integrarla: `cargo check --manifest-path
   vendor/sentinela-core/Cargo.toml` (o `cargo metadata --no-deps`) debe resolver sin el
   workspace de `sentinela`.
5. **Licencia:** `MIT OR Apache-2.0`; conserva el aviso de licencia al vendorizar.

## API pública esperada

`sentinela-core` no lee `config.toml` del taller ni conoce hosts ni locks del taller. Las APIs
pensadas para consumidores externos son:

- `analizar_archivos_en_memoria` — análisis de archivos ya leídos, sin I/O de disco.
- `formatear_para_agente(max_tokens)` — salida compacta acotada para el agente.
- `evaluar_comando_portatil` — política de guardia reutilizable sin nombres del taller (git destructivo, borrado crítico, tuberías a intérprete y lectura de secretos: `.env`, claves ssh y credenciales de CLIs).

## Verificación

- `crates/sentinela-core/Cargo.toml` sin `.workspace = true`.
- `cargo test -p sentinela-core --test sin_hardcodeos_taller` en verde (incluye `base_sin_convenciones_fuera_del_modulo_de_protocolo`: las convenciones del protocolo solo viven en `sentinela-base/src/salud/protocolo_area.rs`).
- Un consumidor con `vendor/sentinela-core` compila en Colab sin la ruta hermana.
