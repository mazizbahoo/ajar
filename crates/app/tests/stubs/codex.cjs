// Stands in for codex: it lists the user's own servers, and as an app server it answers and follows MODE.
const fs = require("fs");
const args = process.argv.slice(2);
const log = (what) => fs.appendFileSync(process.env.STUB_LOG, JSON.stringify(what) + "\n");
const say = (what) => process.stdout.write(JSON.stringify(what) + "\n");
const mode = process.env.MODE;
if (args.includes("mcp")) {
    log({ listed: true });
    console.log(process.env.FOREIGN ?? '[{"name":"mine"}]');
    process.exit(mode === "unlisted" ? 1 : 0);
}
log({ args, secret: process.env.AJAR_MCP_0_0 });
let threads = 0;
const note = (method, params) => say({ method, params });
const finish = (threadId, text) => {
    note("item/agentMessage/delta", { threadId, delta: text });
    note("turn/completed", { threadId, turn: { id: "t", status: "completed" } });
};
const handlers = {
    initialize: () => ({}),
    "account/read": () => (mode === "signed-out" ? { requiresOpenaiAuth: true } : { account: { type: "chatgpt", email: "a@example.com", planType: "plus" } }),
    "model/list": () => ({ data: [{ model: "gpt", displayName: "GPT", isDefault: true }] }),
    "account/rateLimits/read": () => ({ used: 1 }),
    "thread/start": () => ({ thread: { id: `thread-${++threads}` } }),
    "thread/inject_items": () => ({}),
    "turn/interrupt": () => ({}),
};
let left = "";
process.stdin.on("end", () => (log({ end: true }), process.exit(0)));
process.stdin.on("data", (more) => {
    left += more;
    const all = left.split("\n");
    left = all.pop();
    for (const line of all.filter(Boolean)) {
        const { id, method, params, result } = JSON.parse(line);
        log({ method, params, result });
        if (method && handlers[method]) say({ id, result: handlers[method]() });
        if (method === "turn/start") {
            const { threadId } = params;
            if (mode === "late") return setTimeout(() => note("turn/started", { threadId, turn: { id: "late-turn" } }), 400);
            say({ id, result: { turn: { id: "t" } } });
            if (mode === "hangs") return note("item/agentMessage/delta", { threadId, delta: "one" });
            if (mode === "crash") return (process.stderr.write("It broke"), process.exit(4));
            if (mode === "ask") {
                note("item/started", { threadId, item: { id: "c1", type: "mcpToolCall", server: "ajar-files", tool: "read" } });
                const meta = { codex_approval_kind: "mcp_tool_call" };
                return say({ id: "e1", method: "mcpServer/elicitation/request", params: { threadId, serverName: "ajar-files", _meta: meta } });
            }
            note("item/reasoning/summaryTextDelta", { threadId, itemId: "a", summaryIndex: 0, delta: "First" });
            note("item/reasoning/summaryTextDelta", { threadId, itemId: "a", summaryIndex: 1, delta: "Second" });
            say({ id: "x1", method: "item/commandExecution/requestApproval", params: { threadId } });
            finish(threadId, "Hello");
        }
        if (id === "e1") finish("thread-1", result.action);
    }
});
