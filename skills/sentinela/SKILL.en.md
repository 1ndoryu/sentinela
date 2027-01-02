---
name: sentinela
description: "Operate sentinela: quality gate (check/reglas/explicar/problemas/alcance/close), command guard (guardia/hook) and optional build-and-test workshop (cargo/test/run/up/stop/doctor/ruta/cola/uso/self-install/docs-sync)."
argument-hint: "sentinela <subcommand>"
---

# sentinela

[Español](SKILL.md)

`sentinela` is a single Rust binary with three jobs: a **quality gate** (lexical rules, motivated
exceptions, a seal per change fingerprint and task close), a **command guard** (evaluates a
command before it runs and returns `0` allowed or `75` blocked) and **workshop control** (the
optional `taller` layer, on by default).

- **Zero-config public profile:** `check`, `reglas`, `explicar`, `problemas`, `alcance`,
  `guardia`, `hook`, `leer`, `privacidad` and `plugin` work with only the binary and a Git
  repository; they do not read `config.toml`.
- **`taller` layer:** adds `cargo`, `test`, `run`, `up`, `stop`, `status`, `logs`, `open`,
  `precalentar`, `doctor`, `ruta`, `cola`, `uso`, `colab`, `ram`, `kaggle`, `self-install`,
  `docs-sync`, `heavy`, `sweep-dev`, etc. It is configured in `~/.config/sentinela/config.toml`
  (`0600`); the versioned example is `config/config.global.ejemplo.toml`.
- **Without the workshop:** builds with `--no-default-features`; workshop commands answer with
  a clear message and exit code `2`.

## Rules

- Run from the project checkout; never from a loose tree.
- **Do not build by hand** when the workshop is configured: use `sentinela cargo <args>` (it
  routes on its own among the configured engines) and `sentinela test` for the seal; routing
  prints `[sentinela -> …]` with the chosen engine.
- **Large outputs:** do not dump binaries/base64 to stdout and do not read files with MB lines
  with tools that load everything into memory. Use `sentinela leer <file> --tail N` (or
  `--resumen`: bytes, lines, longest line and sha256) and capture remote output with `sentinela
  run --out <file> -- <cmd>` (full output to the file, summary on stdout).
- **Exit codes:** `0` success, `1` findings or failure, `2` invalid usage or configuration, `75`
  deliberate block (guard or queue), `76` overflow (routing already moved to the next engine; do
  not re-queue by hand).
- **`SENTINELA_PASAR=1`** is a human escape hatch of the guard, never used inline by an agent; it
  is audited in `guardia-bypass.log`.
- `sentinela` is beta: an error or false positive is a defect in it. Fix it in its repo
  with a test and reinstall with `sentinela self-install`; do not hide it with `ignore` or go back
  to an old gate.

## Quality gate

- `sentinela check [paths] [--all] [--todos] [--solo-nuevo] [--json] [--sarif] [--alcance
  <manifest>] [--en-taller]`: analyzes the tree and returns `0` if clean or `1` if there are findings; `--all`
  demands zero in the whole repo; `--solo-nuevo` only blocks added or modified lines; `--todos`
  sweeps every active project; `--fix` applies safe fixes (single-recipe rules), `--fix-inseguro` also behavior-changing ones; `--json` adds `reemplazo` and `seguridad` when the rule declares them.
- `sentinela reglas` / `sentinela explicar <rule>`: lists the rules with their family and explains
  one with examples and how to fix it.
- `sentinela reglas --para-agentes`: compact sheet (≤3k tokens) with every rule for an agent's
  context.
- `sentinela problemas [--proyecto <id>] [--area <dir>] [--todos] [--json]`: protocol problems
  (roadmap, git, exceptions, target, debt, branches/worktrees); separates blocking from
  informative. `--area` without `--proyecto` audits the area (size limits of `AGENTS*.md` and of
  every installed skill, D9 drift and warnings); with `--proyecto` it adds the project's own.
- `sentinela alcance`: computes the scope of a change from `git diff` and its fingerprint;
  `--completo`/`--completa` when appropriate.
- `sentinela close <id> --tarea <ID>`: closes a task only with a clean tree, the task out of the
  roadmap and a current seal for the same fingerprint.
- `sentinela hook install [--global]` / `sentinela hook verificar`: installs or verifies the
  `pre-push` hook that requires a green seal.
- `sentinela hook stop-claude|stop-codex|stop-opencode`: finish gate of the harness; reads the
  harness JSON from stdin and rejects with the reason and the exact command when the seal is
  missing, `check --solo-nuevo` fails or protocol invariants remain on disk (roadmap/log/plan
  limits, plan not archived, `bucle-hito`, `git-sin-push`, `AGENTS*.md`/skill over its limit).
- `sentinela hook post-claude`: runtime facts after a failed `Edit`/`Write` (Claude Code); when the tool failed it prints to stderr (exit 2) the current
  lines numbered around the target, or the nearby directory entries when the path is missing
  (≤2 KiB); with no failure it exits `0`.

### Rules and exceptions

- One rule = one file in `crates/sentinela-core/src/reglas/` plus `bueno.<ext>` and `malo.<ext>`
  fixtures in `crates/sentinela-core/tests/fixtures/<rule>/`.
- Motivated exceptions in the repo's `sentinela.toml`: `[[excepcion]]` with `ruta`, `regla`,
  `motivo`, `duenio` and `hasta` (`YYYY-MM-DD`). Without a rule, owner or expiry it is rejected;
  security rules admit no exception.
- `.sentinelaignore` (`.gitignore` syntax) excludes foreign or legacy folders; a subfolder with
  an empty `.sentinelaignore` is ignored entirely.
- `.md` limits: roadmap ≤ 22,000 characters; plans and documentation ≤ 18,000 (`md-largo`). A
  historical document that exceeds them needs a motivated exception in `sentinela.toml`. The
  area's `AGENTS*.md` and installed skills have their limit in `[protocolo]` (18,000 by default,
  warning at 15,000) and per-file or per-skill ceilings in `[protocolo.excepciones]` (a ceiling
  only prevents further growth).
- `carpeta-agente`: warns if `Agente/` is tracked in Git (local protocol documentation that is not
  published). Ignored locally it does not fire; a private repo that tracks it registers a
  motivated exception in `sentinela.toml`, and `sentinela close` blocks if the diff touches
  `Agente/`.

## Guard

- `sentinela guardia on|off|estado` and `sentinela guardia modo aviso|bloqueo`: turns the global
  guard on, off, queries it or changes its mode.
- `sentinela guardia comprobar -- <cmd>`: evaluates a command before running it (`0` allowed, `75`
  blocked) and prints an actionable suggestion.
- `sentinela guardia explicar "<cmd>" [--json]` / `guardia logs [--n N] [--json]`: which rule decides (action, intention, reason, suggestion) and blocks/bypasses by reason.
- **Project policy:** `sentinela.policy.json` at the repo root (or a parent) only tightens the guard: `{"bloquear":[{"patron","motivo","sugerencia"}]}` (case-insensitive substring; any other key is an error); the agent does not edit it: naming it without a pure read is blocked (`guardia-politica-protegida`).
- In `bloqueo` mode it intercepts direct `ssh`/`scp`/`sftp`, heavy local builds (`cargo`, `rustc`,
  `pip`, `pytest`, `python -m`/`python -c`, `npm run`, `npx -y`, `vite`, `bun`, `deno`…; `python script.py`
  passes like `node script.js`), `docker`/`pkill`,
  destructive `git` (`push --force`/`-f` and `--force-with-lease` without the expected SHA — with
  `<ref>:<sha>` of 40 hex it does pass —, `reset --hard`, `clean -fd`, `add .`, `restore .`,
  `stash`, `branch -D`, `rebase -i`) and legacy tools; it suggests `sentinela cargo test <filter>`
  for daily tests.
- **Quota and disk:** the local heavy quota is set in `[guardia]` (`cuota_activa`,
  `cuota_por_ventana`, `cuota_ventana_min`, `cuota_modo`). The disk guard is hard and not bypassed
  by `SENTINELA_PASAR=1`: a local heavy command may only write target/cache to the local RAM
  session (mounted, with enough space and free RAM); on any other disk it is rejected with `75`.
  Remote engines do not go through the local guard.
- **Hooks per harness:** `sentinela guardia instalar-claude|instalar-codex|instalar-opencode|instalar-antigravity`
  installs the matching `PreToolUse` hook (Claude Code and Codex also get `hooks.Stop`; Claude
  Code gets `hooks.PostToolUse`/`PostToolUseFailure` → `sentinela hook post-claude`);
  `sentinela guardia hook-claude` (and variants) evaluates the command. Adapters are idempotent
  and need no `config.toml`. In Capy, `capy-plugin/` (`beforeTool` → `sentinela guardia
  hook-claude`) is added from the review page `tools.plugin.save` returns.
- `sentinela guardia verificar`: compares the global git hooks, the OpenCode plugin and the Claude/Codex/Antigravity hooks with what this binary would write (`OK`, `DESACTUALIZADA` or `no instalada`; `1` if any is outdated). `self-install` refreshes installed pieces and `doctor` adds the `guardianes` check.
- **Login shells:** `scripts/guardia-capy.sh instalar|verificar|desinstalar` adds the block to
  `~/.bash_profile` and the `~/bin/git` wrapper; `scripts/guardia.ps1` does the same interception
  in PowerShell.
- `guardia-bloqueos.log` records every block (date and reason, without the command);
  `guardia-bypass.log` records every use of `SENTINELA_PASAR=1`.

## Workshop (optional layer)

The workshop turns the binary into a build and test accelerator. Configured in
`~/.config/sentinela/config.toml`; `sentinela config doctor` validates the keys and
`sentinela config migrar` generates the config from the workshop.

### Build routing

`sentinela cargo <args>` never asks which machine to build on: it decides on its own, in order,
among the configured engines:

1. **Local RAM** (optional) — RAM disk session for fast `check`/`clippy`/`test`.
2. **Warm workshop machine** — under the heavy queue; the seal is signed there.
3. **Ephemeral CPU pool** — `--release`, `--ignored`, cold target and cross-compilation.
4. **Backup pool** — if the workshop and the main pool are unavailable.
5. **Workshop queue** — if everything is busy, `exit 76` overflows to the next engine; `exit 75`
   is a deliberate block (re-queue as is, do not look for a parallel route).

- `sentinela cargo [--proyecto <id>] [--env=K=V] [--prepath=<dir>] [--en-head] <cargo args…>`:
  routes on its own and prints `[sentinela -> …]`; logs to `motores.log`; if `--release` (or
  `--profile release`) detects `lto = "fat"` in `[profile.release]` and `[profile.release-rapido]`
  exists, it warns and suggests `--profile release-rapido` (~7 min of LTO in Colab). `--env=K=V` is also exported inside the Colab cell, and a project's `[build].distFront` folder travels as a separate layer (`/content/dist-<id>.tar.gz`, SG-208).
- `sentinela test [--proyecto <id>] [--completa --motivo <m>] [--en-head] [FILTER]`: compiles and
  tests only what the scope requires, without repeating what is already green; the seal is signed
  in the workshop. With a `FILTER` and no `--completa` it runs only the scoped stages (`cargo check --tests` + `cargo test -p <crates> <filter>`), no clippy or full suite.
- `sentinela run [--out <file>] [--stall-s N] [--espera-s N] [--colab] [--colab-gpu] [--traer REMOTE:LOCAL] -- <cmd>`:
  one-off heavy command in the workshop with the replica up to date; `--out` leaves the full
  output in a file and the summary on stdout; `--stall-s` cuts a silent run; `--espera-s` sets the
  maximum wait for a Colab pool slot (300 s by default); `--colab --solo-subir` leaves the project
  (and its siblings) in the session without running anything; `--colab --traer REMOTE:LOCAL`
  (repeatable, remote path absolute in the VM) brings files back after the command in 1 MiB
  base64 chunks checking size and sha256 (a failed download returns an error); in `--colab` the
  command shares `CARGO_TARGET_DIR=/content/target/<project>` with `sentinela cargo` (`PATH` with
  `release-rapido` and `release`), so a binary built by one is reused in the same session; a `.sh`
  with a direct `cargo` is not blocked in `--colab` (it is in the warm machine) but warns that it
  does not inherit `--profile release-rapido`; with no Colab slot `--colab` falls back to a box
  (`freestyle-1`/`instabox-1` by priority) rewriting the `/content/...` paths to the box ones
  (`--colab-gpu` and `--solo-subir` do not fall back to boxes).
- `sentinela heavy -- <cmd>`: runs a command under the workshop heavy queue (lock, memory ceiling
  and preflight).
- `sentinela cola`: heavy queue snapshot (holder, waits and expirations). Do not loop with `sleep`
  + `cola`: launch the heavy command, keep doing non-heavy work and look at the queue once when
  you come back. `--liberar <PID>` releases the orphaned turn (kills the holder and its tree; PID shown by `cola`).
- `sentinela ruta [project] [--vivo]` / `sentinela uso [--motores] [--horas N]`: pool order, usage,
  credits/consumption, median/p95 times and top slow commands.
- `sentinela doctor [id]`: workshop health (config, host, queue, replicas and disk).

### Projects and operation

- `sentinela up <id> [--bd|--sin-bd] [--dev|--build] [--permanente]` / `sentinela stop <id>` /
  `sentinela stop --ociosos`: starts, repairs or stops a project and makes it visible from the
  laptop.
- `sentinela status [id]`, `sentinela logs <id>`, `sentinela open <id>`: real status, last log
  lines and reachable URLs.
- `sentinela precalentar [project|--todos] [--instalar-cron]`: brings binaries, `target` and front
  end up to date without starting services.
- `sentinela vigilar`, `sentinela permanente <id> [true|false]`, `sentinela sonda`: recreates
  fallen sessions, the `permanente` flag and the panel JSON.
- `sentinela publicar-host <id>`, `sentinela artefactos`, `sentinela puertos`, `sentinela app <id>`,
  `sentinela bloqueo <id>`, `sentinela alta <id>`, `sentinela ignore <id>` / `unignore <id>`:
  tunnel publishing, artifacts between projects, port map, Windows `.exe`, local lock, registry
  entry and ignored projects.
- `sentinela self-install`: installs the binary in the workshop from the replica (leaves `.prev`;
  requires a clean tree and a code commit; sha256 verified).
- `sentinela docs-sync [--verificar]`: copies the area's `AGENTS*.md` and the installed skills to
  the workshop, with sha256 verified per file; blocks with `1` if any file exceeds its limit and
  `--verificar` only checks. With `[respaldo_docs] activo = true` it chains
  `respaldo-docs --solo-protocolo`.
- `sentinela respaldo-docs [--solo-protocolo] [--proyecto <id>] [--sin-push] [--dry-run]`:
  versions the `AGENTS*.md`/skills and, per project, `roadmap.md` + `Agente/{documentacion/bucle-*.md,
  planes/*.md, lecciones/*.md, prevencion/*.md}` into private GitHub repos (`[respaldo_docs]`:
  `activo`, `repo_protocolo`, `repo_agentes`, `dir_espejo`). It compares by SHA-256 against a local
  mirror clone, commits `chore(respaldo): <file> (±N chars)` as `sentinela` and pushes
  fast-forward (offline it keeps the local commit and warns); the privacy filter blocks secrets
  and private terms; `close` calls it per project (push timeout 2 s).

### Ephemeral pool and GPU

- `sentinela colab up|status|stop|limpiar`: ephemeral pool sessions (CPU/GPU) and their balance;
  `limpiar` frees orphan assignments.
- `sentinela ram up|down|status|limpiar`: local RAM session on the laptop.
- `sentinela kaggle doctor|push|status|output`: **manual GPU engine** for training or long
  batches; it never enters the automatic `cargo`/`test` cascade. It requires `[kaggle] activo =
  true` in `config.toml` and a token in `~/.kaggle/access_token` (never printed). `push` creates a
  private kernel (GPU by default; `--cpu`, `--sin-internet`, `--esperar-gpu` waits up to 5 min for
  a GPU), `status` queries once and `output` downloads with optional SHA-256.

## Configuration

No `config.toml` is needed for the public profile. The workshop uses
`~/.config/sentinela/config.toml` (permissions `0600`, never in the repo); the versioned example
is `config/config.global.ejemplo.toml`. Main sections: `[analisis]`, `[taller]`, `[disco]`,
`[guardia]`, `[local_ram]`, `[overflow]` and `[[overflow.trabajadores]]`, `[sync]`, `[bd]`,
`[registro]`, `[dev_publico]`, `[kaggle]`, `[plugins.<nombre>]`, `[protocolo]` (limits of `AGENTS*.md`/skills, `[protocolo.excepciones]` and
`[protocolo.bucle]`) and `[respaldo_docs]` (versioned backup).

Useful environment variables: `SENTINELA_CONFIG` (alternative path), `SENTINELA_AREA` (area
root), `SENTINELA_PASAR=1` (audited human escape hatch), `SENTINELA_ESTADO` (state directory),
`SENTINELA_USO_LOG` (usage/engine log), `SENTINELA_BIN` (binary to invoke on reinstalls).

## Logs and telemetry

- `motores.log` — duration and engine of each heavy stage.
- `uso.log` — command usage; `esperas.log` — waits in the heavy queue.
- `overflow.log` / `overflow-estado.tsv` / `creditos.tsv` — pool overflows, state and credits.
- `guardia-bloqueos.log` — every guard block (date and reason, without the command);
  `guardia-bypass.log` — every use of `SENTINELA_PASAR=1`.
- `taller-vigilante.log` — watcher passes and idle sessions shut down.
- Reading: `uso --motores`, `cola`, `ruta`, `doctor`.

## Self-improvement and reinstall

1. Reproduce the failure and note file, rule and output in `roadmap.md`.
2. Fix it in `crates/…` with its test (`sentinela cargo test <filter>` or `sentinela test <filter>`).
3. `sentinela check --all` in the repo → 0 findings; commit and push to `main`.
4. Reinstall with `sentinela self-install` (clean tree and HEAD on `main`; workshop
   binary and laptop `.exe` from the same green run, sha256 verified and `.prev` kept;
   never copy the `.exe` by hand).
5. Verify `sentinela --version` and the case that failed.

## Rollback

If `sentinela` fails in a blocking way: restore the `.prev` binary that `self-install` leaves in
the workshop and on the laptop, and revert the configuration or hooks commit that corresponds.
Record the cause in `roadmap.md`.
