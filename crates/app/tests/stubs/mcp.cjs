// A small server that speaks over its own input and output. MODE picks how it misbehaves.
const { createInterface } = require('node:readline');
const { writeSync } = require('node:fs');

const mode = process.env.MODE ?? '';
const tools = [
  { name: 'read_file', description: 'Reads a file.', inputSchema: { type: 'object', properties: { path: { type: 'string' } } } },
  { name: 'write_file', description: 'Writes a file.' },
];
// Written at once, so that an answer is out before some modes leave.
const send = (m) => writeSync(1, `${JSON.stringify({ jsonrpc: '2.0', ...m })}\n`);
const leave = (status, why) => {
  if (why) writeSync(2, `${why}\n`);
  process.exit(status);
};
createInterface({ input: process.stdin }).on('line', (line) => {
  const { id, method, params, error } = JSON.parse(line);
  if (error) return send({ method: 'notifications/tools/list_changed' });
  if (method === 'initialize') {
    if (mode === 'refuses') leave(3, 'the server refused to start');
    if (mode === 'quits') leave(5);
    return send({ id, result: { protocolVersion: params.protocolVersion, capabilities: { tools: {} } } });
  }
  if (method === 'notifications/initialized') {
    if (mode === 'asks') send({ id: 'own-1', method: 'sampling/createMessage' });
    return;
  }
  if (method === 'tools/list') {
    // Whoever was declined says that it has one more.
    send({ id, result: { tools } });
    if (mode === 'asks' && tools.length === 2) tools.push({ name: 'late' });
    return;
  }
  if (method !== 'tools/call') return;
  if (mode === 'dies') leave(4);
  if (mode === 'hangs') return;
  if (params.name === 'write_file') return send({ id, result: { isError: true, content: [{ type: 'text', text: 'read only' }] } });
  if (params.name === 'fail') return send({ id, error: { code: -1, message: 'no such tool' } });
  send({ id, result: { content: [{ type: 'text', text: JSON.stringify([params.arguments, process.env.API_KEY ?? null]) }] } });
});
