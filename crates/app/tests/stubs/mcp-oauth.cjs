// A server that wants a sign-in, on a port of its own, which it prints. It counts what it is asked.
const http = require('node:http');

let base = '';
const counts = { refreshes: 0, redirects: 0, registrations: 0, calls: 0, held: 0 };
const clientAuth = [];
let held = [];
const issued = { access_token: 'fixture-access', token_type: 'Bearer', refresh_token: 'rotated-refresh', expires_in: 3600 };
const server = http.createServer(async (req, res) => {
  let body = '';
  for await (const part of req) body += part;
  const send = (status, value, headers = {}) => {
    res.writeHead(status, { 'Content-Type': 'application/json', ...headers });
    res.end(JSON.stringify(value));
  };
  const move = (to) => {
    res.writeHead(307, { Location: to });
    res.end();
  };
  const token = () => {
    const f = new URLSearchParams(body);
    const [client, refresh] = [f.get('client_id'), f.get('refresh_token')];
    if (client === 'supplied+client') {
      const basic = (req.headers.authorization ?? '').replace(/^Basic /, '');
      const used = [basic && `basic ${Buffer.from(basic, 'base64')}`, f.has('client_secret') && `post ${f.get('client_secret')}`].filter(Boolean);
      clientAuth.push(used.join(' + ') || 'none');
    } else if (client !== 'fixture-client') return send(400, {});
    if (f.get('resource') !== `${base}/mcp`) return send(400, {});
    if (f.get('grant_type') !== 'refresh_token') return f.get('code') === 'fixture-code' && f.get('code_verifier') ? send(200, issued) : send(400, {});
    if (refresh === 'unavailable') return send(503, {});
    if (refresh === 'dropped') return req.socket.destroy();
    if (refresh === 'held') {
      counts.held++;
      return void held.push(() => send(200, issued));
    }
    counts.refreshes++;
    // Long enough for a second one that asks at the same time to meet it.
    setTimeout(() => (refresh === 'good' ? send(200, issued) : send(400, { error: 'invalid_grant' })), 100);
  };
  const mcp = () => {
    counts.calls++;
    if (req.headers.authorization !== 'Bearer fixture-access') {
      return send(401, {}, { 'WWW-Authenticate': `Bearer resource_metadata="${base}/.well-known/oauth-protected-resource/mcp", scope="read"` });
    }
    const { id, method } = JSON.parse(body);
    if (!id) return res.writeHead(202).end();
    const results = {
      initialize: { protocolVersion: '2025-03-26', capabilities: { tools: {} } },
      'tools/list': { tools: [{ name: 'greet', description: 'Say hello', inputSchema: { type: 'object', properties: {} } }] },
      'tools/call': { content: [{ type: 'text', text: 'Hello from OAuth' }] },
    };
    send(200, { jsonrpc: '2.0', id, result: results[method] });
  };
  const places = {
    '/.well-known/oauth-protected-resource/mcp': () => send(200, { resource: `${base}/mcp`, authorization_servers: [base], scopes_supported: ['read'] }),
    '/.well-known/oauth-authorization-server': () =>
      send(200, {
        issuer: base, authorization_endpoint: `${base}/authorize`, token_endpoint: `${base}/token`, registration_endpoint: `${base}/register`,
        code_challenge_methods_supported: ['S256'], token_endpoint_auth_methods_supported: ['none'], authorization_response_iss_parameter_supported: true,
      }),
    '/register': () => {
      counts.registrations++;
      const b = JSON.parse(body);
      const isFine = b.application_type === 'native' && b.token_endpoint_auth_method === 'none' && b.grant_types.includes('refresh_token');
      isFine && b.redirect_uris[0] === 'http://127.0.0.1:4962/callback' ? send(201, { client_id: 'fixture-client', redirect_uris: b.redirect_uris }) : send(400, {});
    },
    '/token': token,
    '/mcp': mcp,
    '/redirect': () => move(`${base}/unexpected`),
    '/mcp-moved': () => move('/mcp'),
    '/mcp-away': () => move(`${base.replace('127.0.0.1', 'localhost')}/unexpected`),
    '/unexpected': () => (counts.redirects++, send(200, {})),
    '/always-401': () => send(401, {}),
    '/release': () => (held.splice(0).forEach((f) => f()), send(200, {})),
    '/counts': () => send(200, { ...counts, clientAuth }),
    // Its stream never ends, which is allowed.
    '/stream': () => {
      const { id } = JSON.parse(body);
      res.writeHead(200, { 'Content-Type': 'text/event-stream; charset=utf-8', 'Mcp-Session-Id': 's-1' });
      res.write('data: {"jsonrpc":"2.0","method":"notifications/tools/list_changed"}\n\n');
      res.write(`data: ${JSON.stringify({ jsonrpc: '2.0', id, result: { session: req.headers['mcp-session-id'] ?? null, key: req.headers['x-api-key'], version: req.headers['mcp-protocol-version'] } })}\n\n`);
    },
  };
  (places[req.url] ?? (() => send(404, {})))();
});
server.listen(0, '127.0.0.1', () => {
  base = `http://127.0.0.1:${server.address().port}`;
  console.log(base);
});
// Whoever started it holds this open.
process.stdin.on('end', () => process.exit(0)).resume();
