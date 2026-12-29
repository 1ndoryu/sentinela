// Guard de sentinela para OpenCode V2.
// Instalar: `sentinela guardia instalar-opencode` (copia este archivo a
// ~/.config/opencode/plugins/sentinela-guardia.js). Revisa cada comando con
// `sentinela guardia hook-claude` antes de ejecutarlo; no acepta SENTINELA_PASAR inline.
import { Plugin } from "@opencode/plugin"
import { spawnSync } from "node:child_process"
import { existsSync } from "node:fs"
import { join } from "node:path"

function buscarBinario() {
  const casa = process.env.USERPROFILE || process.env.HOME || ""
  const candidatos = [
    process.env.SENTINELA_BIN,
    casa && join(casa, "bin", "sentinela.exe"),
    casa && join(casa, ".local", "bin", "sentinela"),
    "sentinela",
  ].filter((p) => typeof p === "string" && p.length > 0)
  return candidatos.find((p) => p === "sentinela" || existsSync(p)) || "sentinela"
}

const binario = buscarBinario()

function revisar(comando, workdir) {
  if (typeof comando !== "string" || !comando.trim()) return
  const cwd = workdir || process.cwd()
  const entrada = JSON.stringify({ tool_input: { command: comando, cwd, workdir: cwd } })
  const r = spawnSync(binario, ["guardia", "hook-claude"], {
    input: entrada,
    encoding: "utf8",
    windowsHide: true,
    timeout: 10000,
  })
  if (r.error) {
    throw new Error(`sentinela guardia no se pudo ejecutar (${r.error.message})`)
  }
  if (r.status !== 0) {
    const detalle = (r.stderr || r.stdout || "").trim() || "comando bloqueado por sentinela guardia"
    throw new Error(detalle)
  }
}

// SG-199: gate en el finish. `experimental.idle` corre justo antes de que la sesión quede ociosa;
// si el código no tiene sello o `check --solo-nuevo` falla, el motivo vuelve al agente como mensaje
// sintético en la misma ejecución. Se avisa una sola vez por sesión para no hacer bucle.
const avisados = new Set()

function motivoDelFinish() {
  const r = spawnSync(binario, ["hook", "stop-opencode"], {
    input: JSON.stringify({ cwd: process.cwd() }),
    encoding: "utf8",
    windowsHide: true,
    timeout: 30000,
  })
  if (r.error || r.status !== 0) return ""
  try {
    const decision = JSON.parse(r.stdout || "{}")
    return decision.decision === "block" && typeof decision.reason === "string" ? decision.reason : ""
  } catch {
    return ""
  }
}

export default Plugin.define({
  id: "sentinela.guardia",
  async setup(ctx) {
    // Herramientas: `shell` directo y `tools.shell` dentro de `execute`.
    await ctx.tool.hook("execute.before", (event) => {
      const input = event.input || {}
      if (!["shell", "bash"].includes(event.tool)) return
      revisar(input.command, input.workdir || input.cwd)
    })
    // Shell directo de la API/UI (`POST /api/session/{id}/shell` y terminal): no pasa por tools.
    await ctx.shell.hook("create.before", (event) => {
      revisar(event.command, event.workdir || event.cwd)
    })
    // Gate en el finish: devuelve el motivo al agente en la misma ejecución.
    await ctx.session.hook("experimental.idle", async (event) => {
      if (!event || avisados.has(event.sessionID)) return
      const motivo = motivoDelFinish()
      if (!motivo) return
      avisados.add(event.sessionID)
      await ctx.session.synthetic({ sessionID: event.sessionID, text: motivo })
    })
  },
})
