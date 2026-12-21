// One way to add a tool or a prompt: it is registered only when the token carries every scope it
// needs (the server checks the same scopes per path; hiding the tool just spares Claude a 403), and
// every tool answers the same way: JSON or a sentence on success, a short message on failure.
import type { McpServer } from "@modelcontextprotocol/sdk/server/mcp.js";
import type { ZodRawShape } from "zod";
import { JoyError, type JoyClient } from "./client.ts";

export const MONEY = ["money:read"];
export const DATES = ["dates:read"];
export const BOTH = ["money:read", "dates:read"];

export interface Ctx {
  server: McpServer;
  client: JoyClient;
  /** The token's scopes on the remote server; undefined locally (stdio), where everything is offered. */
  scopes?: string[];
}

export const allowed = (ctx: Ctx, needs: readonly string[]) =>
  !ctx.scopes || needs.every((s) => ctx.scopes!.includes(s));

export interface ToolSpec {
  scopes: readonly string[];
  description: string;
  input?: ZodRawShape;
  /** Changes data in joy. Every write is keyed, so a retry is done once. */
  write?: boolean;
  destructive?: boolean;
  /** Shown when the failure has no message of its own (a network error). */
  fallback?: string;
}

export function tool(
  ctx: Ctx,
  name: string,
  spec: ToolSpec,
  run: (args: any) => Promise<unknown>,
) {
  if (!allowed(ctx, spec.scopes)) return;
  ctx.server.registerTool(
    name,
    {
      description: spec.description,
      inputSchema: spec.input ?? {},
      annotations: spec.write
        ? { readOnlyHint: false, destructiveHint: !!spec.destructive, idempotentHint: true, openWorldHint: false }
        : { readOnlyHint: true, openWorldHint: false },
    },
    async (args: Record<string, unknown>) => {
      try {
        const out = await run(args);
        return text(typeof out === "string" ? out : JSON.stringify(out, null, 2));
      } catch (e) {
        return failed(e, spec.fallback ?? "Request failed.");
      }
    },
  );
}

export function prompt(
  ctx: Ctx,
  name: string,
  scopes: readonly string[],
  meta: { title: string; description: string; argsSchema?: ZodRawShape },
  build: (args: any) => string,
) {
  if (!allowed(ctx, scopes)) return;
  ctx.server.registerPrompt(name, meta, (args: any) => ({
    messages: [{ role: "user" as const, content: { type: "text" as const, text: build(args ?? {}) } }],
  }));
}

const text = (t: string) => ({ content: [{ type: "text" as const, text: t }] });

/** joy's own message, or one of ours (a bad amount); never a raw network error. */
export function failed(e: unknown, fallback: string) {
  const ours = e instanceof JoyError || (e instanceof Error && !(e instanceof TypeError));
  return { isError: true, ...text(ours ? (e as Error).message : fallback) };
}
