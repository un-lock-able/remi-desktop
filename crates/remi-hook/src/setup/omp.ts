// Installed by remi-hook for Oh My Pi.
import { execFile } from "node:child_process";
import type { ExtensionAPI, ExtensionContext } from "@oh-my-pi/pi-coding-agent";

const hook = "__REMI_HOOK__";
const reads = new Set(["read", "find", "grep", "ls", "ast_grep", "fetch"]);
const writes = new Set(["edit", "write", "ast_edit"]);
type Pose = "edit-start" | "read-start" | "tool-end";

// Queue the short hook processes in event order. Only shutdown waits for the queue.
// Only metadata crosses the process boundary; tool arguments and message text stay in omp.
export default function (pi: ExtensionAPI) {
  let pending = Promise.resolve();
  let session: string | undefined;
  let lastSignal: string | undefined;
  let interrupted = false;
  const tools = new Map<string, Pose>();
  const prompts = new Set<string>();

  function send(event: string, id: string, ctx: ExtensionContext) {
    const args = ["signal", event, "--harness", "oh-my-pi", "--session", id];
    const title = pi.getSessionName()?.trim();
    if (title) args.push("--title=" + title);
    const cwd = ctx.cwd;
    pending = pending.then(() => new Promise<void>((done) => {
      try {
        execFile(hook, args, { cwd, windowsHide: true, timeout: 1500 }, () => done());
      } catch {
        done();
      }
    }));
  }

  function reset() {
    tools.clear();
    prompts.clear();
    interrupted = false;
    lastSignal = undefined;
  }

  // A switch or fork may keep the extension instance alive under a new session ID.
  function select(ctx: ExtensionContext) {
    const id = ctx.sessionManager.getSessionId();
    if (session !== id) {
      if (session) send("session-end", session, ctx);
      session = id;
      reset();
    }
    return id;
  }

  function pose(event: string, ctx: ExtensionContext) {
    const id = select(ctx);
    if (lastSignal === event) return;
    lastSignal = event;
    send(event, id, ctx);
  }

  function activity(ctx: ExtensionContext) {
    if (prompts.size) return pose("approval-asked", ctx);
    // Prefer an active edit over an overlapping read. Unknown tools leave Remi thinking.
    const active = [...tools.values()];
    pose(active.includes("edit-start") ? "edit-start" : active.includes("read-start") ? "read-start" : "tool-end", ctx);
  }

  pi.on("session_switch", (_event, ctx) => { select(ctx); });
  pi.on("session_branch", (_event, ctx) => { select(ctx); });
  pi.on("agent_start", (_event, ctx) => {
    select(ctx);
    reset();
    pose("turn-start", ctx);
  });
  pi.on("tool_execution_start", (event, ctx) => {
    select(ctx);
    if (event.toolName === "ask") prompts.add("ask:" + event.toolCallId);
    tools.set(event.toolCallId, writes.has(event.toolName) ? "edit-start" : reads.has(event.toolName) ? "read-start" : "tool-end");
    activity(ctx);
  });
  pi.on("tool_execution_end", (event, ctx) => {
    select(ctx);
    prompts.delete("ask:" + event.toolCallId);
    tools.delete(event.toolCallId);
    activity(ctx);
  });
  pi.on("tool_approval_requested", (event, ctx) => {
    if (event.sessionId !== ctx.sessionManager.getSessionId()) return;
    select(ctx);
    prompts.add(event.toolCallId);
    activity(ctx);
  });
  pi.on("tool_approval_resolved", (event, ctx) => {
    if (event.sessionId !== ctx.sessionManager.getSessionId()) return;
    select(ctx);
    if (prompts.delete(event.toolCallId)) activity(ctx);
  });
  pi.on("message_update", (event, ctx) => {
    if (event.assistantMessageEvent.type === "text_delta" && !prompts.size && !tools.size) pose("reply", ctx);
  });
  pi.on("turn_end", (event, ctx) => {
    select(ctx);
    if (event.message.role === "assistant") {
      interrupted = event.message.stopReason === "aborted" || event.message.stopReason === "error";
    }
  });
  pi.on("agent_end", (event, ctx) => {
    select(ctx);
    if (event.willContinue) return;
    pose(interrupted ? "turn-interrupted" : "turn-end", ctx);
  });
  pi.on("session_shutdown", (_event, ctx) => {
    if (session) send("session-end", session, ctx);
    session = undefined;
    reset();
    return pending;
  });
}
