// Stands in for claude and codex on a plan. What is used of it stands in the file LIMITS, which a test changes.
const fs = require("fs");
const path = require("path");
const args = process.argv.slice(2);
const say = (what) => process.stdout.write(JSON.stringify(what) + "\n");
const log = (what) => fs.appendFileSync(process.env.STUB_LOG, JSON.stringify(what) + "\n");
const now = () => JSON.parse(fs.readFileSync(process.env.LIMITS, "utf8"));
const lines = (each) => {
    let left = "";
    process.stdin.on("data", (more) => {
        left += more;
        const all = left.split("\n");
        left = all.pop();
        all.filter(Boolean).map((l) => JSON.parse(l)).forEach(each);
    });
    process.stdin.on("end", () => process.exit(0));
};
if (args[0] === "--version") console.log("2.4.1 (Stub)");
else if (args[0] === "auth") console.log('{"loggedIn": true}');
else if (args.includes("mcp")) console.log("[]");
else if (process.env.AS === "claude") {
    lines(({ type, request_id, request }) => {
        if (type !== "control_request") return;
        const isStart = request.subtype === "initialize";
        if (!isStart) log({ read: "claude" });
        const response = isStart
            ? { models: [{ value: "opus", displayName: "Opus" }], account: { email: "a@example.com", subscriptionType: "max" } }
            : { subscription_type: "max", rate_limits_available: true, rate_limits: now().claude };
        say({ type: "control_response", response: { subtype: now().claude ? "success" : "error", request_id, response } });
    });
} else {
    const handlers = {
        initialize: () => ({}),
        "account/read": () => ({ account: now().account ? { type: now().account } : { type: "chatgpt", email: "a@example.com", planType: "plus" } }),
        "model/list": () => ({ data: [{ model: "gpt", displayName: "GPT", isDefault: true }] }),
        "account/rateLimits/read": () => (log({ read: "codex" }), now().codex),
        "account/rateLimitResetCredit/consume": (params) => (log({ consume: params }), { outcome: now().outcome }),
    };
    lines(({ id, method, params }) => handlers[method] && say({ id, result: handlers[method](params) }));
}
