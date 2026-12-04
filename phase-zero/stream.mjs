import { ProviderError, request } from './oauth.mjs';

const endpoint = 'https://api.openai.com/v1';
const maxEventSize = 256_000;

export async function chooseModel(access, signal) {
  const response = await request(`${endpoint}/models`, {
    headers: { Authorization: `Bearer ${access}` },
    signal: AbortSignal.any([signal, AbortSignal.timeout(20_000)]),
  }, 'Model catalog');
  const { models } = await response.json();
  const choices = models?.filter(model => model.visibility === 'list' && model.slug) ?? [];
  const choice = choices.find(model => model.slug === 'gpt-6.2-sol') ?? choices[0];
  if (!choice) throw new Error('The account has no visible model for the proof.');
  return choice.slug;
}

export async function readEvents(body, signal, onText) {
  let pending = '';
  let data = '';
  let output = '';
  for await (const chunk of body.pipeThrough(new TextDecoderStream())) {
    pending += chunk;
    if (pending.length + data.length > maxEventSize) throw new Error('Oversized inference event.');
    let newline;
    while ((newline = pending.indexOf('\n')) !== -1) {
      const line = pending.slice(0, newline).replace(/\r$/u, '');
      pending = pending.slice(newline + 1);
      if (line.startsWith('data:')) {
        data += line.slice(5).trimStart() + '\n';
        continue;
      }
      if (line || !data) continue;
      const event = JSON.parse(data);
      data = '';
      switch (event.type) {
        case 'response.output_text.delta': {
          if (typeof event.delta !== 'string') throw new Error('Invalid text event.');
          output += event.delta;
          if (output.length > 16_000) throw new Error('Proof output exceeded its local limit.');
          onText(event.delta);
          signal.throwIfAborted();
          break;
        }
        case 'response.completed':
          if (!output.trim()) throw new Error('Completed inference supplied no spoken text.');
          return output;
        case 'response.failed':
        case 'response.incomplete':
        case 'error':
          throw new ProviderError(event.type, 200, event.response?.error?.code ?? event.code);
      }
    }
  }
  throw new Error('Inference stream ended before response.completed.');
}

export async function infer(access, model, history, signal, onText, { instructions } = {}) {
  const response = await request(`${endpoint}/responses`, {
    method: 'POST',
    headers: {
      Authorization: `Bearer ${access}`,
      'Content-Type': 'application/json',
      Accept: 'text/event-stream',
    },
    body: JSON.stringify({ model, input: history, store: false, stream: true, instructions }),
    signal,
  }, 'Inference');
  const media = response.headers.get('content-type')?.split(';')[0].trim().toLowerCase();
  if (media && media !== 'text/event-stream') {
    await response.body?.cancel();
    const safeMedia = /^[a-z0-9!#$&^_.+-]+\/[a-z0-9!#$&^_.+-]+$/u.test(media ?? '') ? media : 'missing or invalid';
    const requestId = response.headers.get('x-request-id');
    const safeId = /^req_[a-z0-9_]{1,128}$/i.test(requestId ?? '') ? ` [${requestId}]` : '';
    throw new Error(`Unexpected inference response (HTTP ${response.status}, ${safeMedia})${safeId}.`);
  }
  return readEvents(response.body, signal, onText);
}
