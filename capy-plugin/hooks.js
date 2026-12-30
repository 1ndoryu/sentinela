// Guardia de sentinela para Capy (SG-211): antes de cada comando Bash, pregunta a
// `sentinela guardia hook-claude` (el mismo contrato JSON que Claude Code) y bloquea con su
// motivo si el binario responde 2 (modo bloqueo). Si `sentinela` no esta en la maquina, bash
// devuelve 127 y el comando pasa: el hook nunca bloquea por su cuenta.
import { definePlugin } from "@capy/plugin-sdk";

export default definePlugin({
  name: "sentinela-guardia",
  hooks: {
    beforeTool: [
      {
        id: "guardia-bash",
        description: "Bloquea comandos vetados por `sentinela guardia`",
        match: ["bash"],
        timeoutSeconds: 30,
        async run(event, ctx) {
          if (event.tool !== "bash") return;
          const command = event.input && typeof event.input.command === "string" ? event.input.command : "";
          if (!command.trim()) return;
          const entrada = JSON.stringify({ tool_name: "Bash", tool_input: { command }, cwd: ctx.repoDir });
          const res = await ctx.exec("bash", ["-lc", "sentinela guardia hook-claude"], { input: entrada, timeoutMs: 20000 });
          if (res.exitCode !== 2) return;
          const motivo = (res.stderr || res.stdout || "guardia: comando bloqueado").trim();
          return { block: motivo };
        },
      },
    ],
  },
});
