// Stands in for claude, grok, opencode and cursor. It writes down how it was started and what it was told, and does
// what MODE says.
const fs = require("fs");
const args = process.argv.slice(2);
const log = (what) => fs.appendFileSync(process.env.STUB_LOG, JSON.stringify(what) + "\n");
const say = (what) => process.stdout.write(JSON.stringify(what) + "\n");
const words = (text) => say({ type: "stream_event", event: { delta: { type: "text_delta", text } } });
const done = () => say({ type: "result", is_error: false, usage: { input_tokens: 1, output_tokens: 2 } });
log({ args, env: { PWD: process.env.PWD, NO_COLOR: process.env.NO_COLOR, OWN: process.env.OWN } });

const lines = (each, end = () => {}) => {
    let left = "";
    process.stdin.on("data", (more) => {
        left += more;
        const all = left.split("\n");
        left = all.pop();
        all.filter(Boolean).forEach(each);
    });
    process.stdin.on("end", end);
};
const tool = async () => {
    const own = JSON.parse(process.env.OPENCODE_CONFIG_CONTENT);
    const { url, headers } = Object.values(own.mcp.servers)[0];
    const post = async (body, more = {}) => {
        const answer = await fetch(url, { method: "POST", headers: { ...headers, ...more }, body: JSON.stringify({ jsonrpc: "2.0", ...body }) });
        return { status: answer.status, body: await answer.text() };
    };
    const call = { id: 2, method: "tools/call", params: { name: "tool_0", arguments: { a: 1 } } };
    log({ stranger: (await post(call, { Authorization: "Bearer guess" })).status, page: (await post(call, { Origin: "http://evil.example" })).status });
    log({ started: (await post({ method: "notifications/initialized" })).status });
    log({ list: JSON.parse((await post({ id: 1, method: "tools/list" })).body).result.tools.map((t) => t.name) });
    log({ said: JSON.parse((await post(call)).body).result.content[0].text });
    if (process.env.MODE === "tool-again") await post(call).catch(() => {});
    say({ type: "text", sessionID: "ses_1", part: { text: "Done" } });
};

const modes = {
    plain: () => lines((line) => log({ told: line }), () => (words("Hel"), words("lo"), done())),
    ask: () => lines((line) => {
        const what = JSON.parse(line);
        if (what.type === "user") {
            say({ type: "control_request", request_id: "x", request: { subtype: "other" } });
            return say({ type: "control_request", request_id: "r1", request: { subtype: "can_use_tool", tool_name: "mcp__files__read", input: { path: "a" } } });
        }
        log({ answer: what.response });
        if (what.response.request_id === "r1") (words(what.response.response.behavior), done());
    }),
    fails: () => { process.stderr.write("\u001b[31mNo such model\u001b[0m\n"); process.exit(2); },
    hangs: () => (words("one"), setInterval(() => {}, 1000)),
    grok: () => {
        if (args[0] === "sessions") return;
        const file = args[args.indexOf("--prompt-file") + 1];
        log({ file, prompt: fs.readFileSync(file, "utf8") });
        say({ type: "system", session_id: "ses_g" });
        done();
    },
    tool: () => args[0] === "run" && tool(),
    "tool-again": () => args[0] === "run" && tool(),
    probe: () => {
        const [first] = args;
        if (first === "--version") return console.log("2.4.1 (Stub)");
        if (first === "auth" || first === "status") return console.log('{"loggedIn": true}');
        if (first === "--list-models") return console.log("composer - Composer 9");
        if (first === "models") return console.log("You are not authenticated.\n * grok-4");
        if (first === "serve") return (say({ url: "http://127.0.0.1:4096" }), lines(() => {}, () => process.exit(0)));
        lines((line) => {
            const { request_id, request } = JSON.parse(line);
            const response = request.subtype === "initialize"
                ? { models: [{ value: "opus", displayName: "Opus" }], account: { email: "a@example.com", subscriptionType: "max" } }
                : { title: "“Cats at home.”" };
            say({ type: "control_response", response: { request_id, response } });
        });
    },
};
modes[process.env.MODE]();
