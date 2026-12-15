// Minimal OpenAI-compatible provider for E2E runs. It lets the AI UI and the
// streaming proxy run without network access, API keys, or provider cost.
import { createServer } from 'node:http';

const PORT = Number(process.env.FAKE_AI_PORT || 8093);
const HOST = '127.0.0.1';

function sseChunk(payload) {
	return `data: ${JSON.stringify(payload)}\n\n`;
}

const server = createServer((req, res) => {
	if (req.method === 'GET' && req.url === '/health') {
		res.writeHead(200, { 'content-type': 'text/plain' });
		res.end('ok');
		return;
	}

	if (req.method !== 'POST' || !req.url?.endsWith('/chat/completions')) {
		res.writeHead(404, { 'content-type': 'text/plain' });
		res.end('not found');
		return;
	}

	// Drain the request body before replying; the content is not needed.
	req.resume();
	req.on('end', () => {
		res.writeHead(200, {
			'content-type': 'text/event-stream',
			'cache-control': 'no-cache',
			connection: 'keep-alive'
		});

		res.write(sseChunk({ choices: [{ delta: { content: 'Halo' } }] }));
		setTimeout(() => {
			res.write(
				sseChunk({
					choices: [{ delta: { content: ' dari fake provider.' } }],
					usage: { prompt_tokens: 12, completion_tokens: 4 }
				})
			);
			res.write('data: [DONE]\n\n');
			res.end();
		}, 120);
	});
});

server.listen(PORT, HOST, () => {
	console.log(`fake AI provider listening on http://${HOST}:${PORT}`);
});
