import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import './style.css';

type Phase = 'booting' | 'auth-required' | 'idle' | 'wake-listening' | 'activated'
  | 'listening' | 'transcribing' | 'routing' | 'executing-local' | 'awaiting-consent'
  | 'thinking-online' | 'speaking' | 'interrupted' | 'offline' | 'paused' | 'error'
  | 'shutting-down' | 'unavailable';

type Settings = {
  wake_enabled: boolean;
  background: boolean;
  captions: boolean;
  sensitivity: number;
  online: boolean;
  news_at_launch: boolean;
  retention_days: number;
  autostart: boolean;
  setup_complete: boolean;
  speech_language: string;
};

type Snapshot = {
  revision: number;
  phase: Phase;
  microphone: boolean;
  paused: boolean;
  settings: Settings;
  models: string;
  connected: boolean;
  roots: string[];
  caption: string;
  notice: string;
  consent: { id: number; text: string } | null;
  news_status: string;
  news: { headline: string; source: string; date: string }[];
};

const labels: Record<Phase, string> = {
  booting: 'Starting',
  'auth-required': 'ChatGPT sign-in needed',
  idle: 'Ready',
  'wake-listening': 'Say “Sana”',
  activated: 'Wake word detected',
  listening: 'Listening',
  transcribing: 'Transcribing locally',
  routing: 'Checking command',
  'executing-local': 'Working on this device',
  'awaiting-consent': 'Review online question',
  'thinking-online': 'Waiting for ChatGPT',
  speaking: 'Speaking',
  interrupted: 'Interrupted',
  offline: 'Online reasoning is unavailable',
  paused: 'Listening paused',
  error: 'Voice needs attention',
  'shutting-down': 'Shutting down',
  unavailable: 'Desktop connection unavailable',
};

const status = document.querySelector<HTMLParagraphElement>('#phase')!;
const dialog = document.querySelector<HTMLDialogElement>('dialog[aria-labelledby="status-heading"]')!;
const onlineDialog = document.querySelector<HTMLDialogElement>('#confirm-online')!;
const canvas = document.querySelector<HTMLCanvasElement>('#orb')!;
const context = canvas.getContext('2d')!;
const reducedMotion = matchMedia('(prefers-reduced-motion: reduce)');
const goldenAngle = Math.PI * (3 - Math.sqrt(5));
const particles = Array.from({ length: 540 }, (_, index) => {
  const y = 1 - 2 * (index + 0.5) / 540;
  const ring = Math.sqrt(1 - y * y);
  const angle = index * goldenAngle;
  return { x: Math.cos(angle) * ring, y, z: Math.sin(angle) * ring };
});

let phase: Phase = 'booting';
let frame = 0;
let lastFrameTime = 0;
let current: Snapshot | undefined;

function draw(now: number) {
  const size = canvas.width;
  const midpoint = size / 2;
  const tick = reducedMotion.matches ? 0 : now / 1000;
  const active = phase === 'speaking' || phase === 'listening' || phase === 'activated';
  const rhythm = phase === 'speaking' ? 9 : 4;
  const radius = size * (active ? 0.348 + 0.012 * Math.sin(tick * rhythm) : 0.326);
  const rotation = tick * (phase === 'thinking-online' || phase === 'transcribing' ? 0.42 : 0.21);
  const sine = Math.sin(rotation);
  const cosine = Math.cos(rotation);
  context.clearRect(0, 0, size, size);
  const glow = context.createRadialGradient(midpoint, midpoint, radius * 0.3, midpoint, midpoint, size * 0.49);
  glow.addColorStop(0, 'rgba(91, 180, 255, 0.24)');
  glow.addColorStop(0.66, 'rgba(23, 104, 242, 0.13)');
  glow.addColorStop(1, 'rgba(17, 78, 182, 0)');
  context.fillStyle = glow;
  context.fillRect(0, 0, size, size);
  for (const point of particles) {
    const x = point.x * cosine - point.z * sine;
    const z = point.x * sine + point.z * cosine;
    const depth = (z + 1) / 2;
    const scale = 2.8 / (2.8 - z * 0.28);
    const positionX = midpoint + x * radius * scale;
    const positionY = midpoint + point.y * radius * scale;
    context.fillStyle = `rgba(107, 195, 255, ${0.12 + depth * 0.82})`;
    context.beginPath();
    context.arc(positionX, positionY, size * (0.0016 + depth * 0.002), 0, 2 * Math.PI);
    context.fill();
  }
}

function animate(now: number) {
  const interval = phase === 'speaking' ? 1000 / 45 : 1000 / 24;
  if (now - lastFrameTime >= interval) {
    draw(now);
    lastFrameTime = now;
  }
  frame = requestAnimationFrame(animate);
}

function repaint() {
  cancelAnimationFrame(frame);
  frame = 0;
  if (document.hidden) return;
  lastFrameTime = performance.now();
  draw(lastFrameTime);
  if (!reducedMotion.matches) frame = requestAnimationFrame(animate);
}

function setPhase(next: Phase) {
  phase = next;
  status.textContent = labels[next];
  status.dataset.phase = next;
  repaint();
}

function fit() {
  const size = Math.round(canvas.clientWidth * Math.min(devicePixelRatio, 1.8));
  canvas.width = canvas.height = Math.max(1, size);
  repaint();
}

function byId<T extends HTMLElement = HTMLElement>(id: string): T {
  return document.getElementById(id) as T;
}

const inputs = {
  'wake-enabled': 'wake_enabled',
  'wake-background': 'background',
  captions: 'captions',
  'online-enabled': 'online',
  'news-at-launch': 'news_at_launch',
  autostart: 'autostart',
} as const;

function render(snapshot: Snapshot) {
  if (current && snapshot.revision < current.revision) return;
  const previous = current;
  current = snapshot;
  if (phase !== snapshot.phase) setPhase(snapshot.phase);
  byId('mic-status').textContent = snapshot.microphone ? 'Microphone active' : 'Microphone off';
  byId('open-status').dataset.active = String(snapshot.microphone);
  byId('caption').textContent = snapshot.caption;
  byId('caption').hidden = !snapshot.settings.captions || !snapshot.caption;
  byId('pause-listening').textContent = snapshot.paused ? 'Resume listening' : 'Pause listening';
  byId<HTMLButtonElement>('pause-listening').disabled = !snapshot.settings.wake_enabled;
  byId('models').textContent = snapshot.models;
  byId('connection').textContent = snapshot.connected ? 'ChatGPT plan connected.' : 'ChatGPT plan disconnected.';
  byId('settings-result').textContent = snapshot.notice;
  byId('news-status').textContent = snapshot.news_status;
  for (const [id, key] of Object.entries(inputs)) byId<HTMLInputElement>(id).checked = snapshot.settings[key];
  byId<HTMLInputElement>('wake-background').disabled = !snapshot.settings.wake_enabled;
  byId<HTMLInputElement>('news-at-launch').disabled = !snapshot.settings.online;
  byId<HTMLInputElement>('sensitivity').value = String(snapshot.settings.sensitivity);
  byId<HTMLSelectElement>('retention').value = String(snapshot.settings.retention_days);
  byId<HTMLSelectElement>('speech-language').value = snapshot.settings.speech_language;

  if (!previous || JSON.stringify(snapshot.roots) !== JSON.stringify(previous.roots)) {
    const rows = snapshot.roots.map((root, index) => {
      const row = document.createElement('li');
      row.textContent = root;
      const button = document.createElement('button');
      button.type = 'button';
      button.textContent = 'Remove';
      button.addEventListener('click', () => void action('remove_folder', { index }));
      row.append(button);
      return row;
    });
    byId('roots').replaceChildren(...rows);
  }
  if (!previous || JSON.stringify(snapshot.news) !== JSON.stringify(previous.news)) {
    byId('news').replaceChildren(...snapshot.news.map((item, index) => {
      const row = document.createElement('li');
      row.textContent = `${item.headline} · ${item.source} · ${item.date}`;
      const button = document.createElement('button');
      button.type = 'button';
      button.textContent = 'Source';
      button.addEventListener('click', () => void action('open_news', { index }));
      row.append(button);
      return row;
    }));
  }
  if (!previous && !snapshot.settings.setup_complete && !dialog.open) dialog.showModal();
  if (snapshot.consent && snapshot.consent.id !== previous?.consent?.id) {
    byId('question-preview').textContent = snapshot.consent.text;
    if (dialog.open) dialog.close();
    if (!onlineDialog.open) onlineDialog.showModal();
  } else if (!snapshot.consent && onlineDialog.open) {
    onlineDialog.close();
  }
}

async function action(command: string, args?: Record<string, unknown>) {
  try {
    render(await invoke<Snapshot>(command, args));
  } catch (error) {
    byId('settings-result').textContent = typeof error === 'string' ? error : 'SANA could not complete the action.';
  }
}

for (const [id, key] of Object.entries(inputs)) {
  const field = byId<HTMLInputElement>(id);
  field.addEventListener('change', () => void action('set_boolean', { key, value: field.checked }));
}
const sensitivity = byId<HTMLInputElement>('sensitivity');
sensitivity.addEventListener('change', () => void action('set_number', { key: 'sensitivity', value: Number(sensitivity.value) }));
const retention = byId<HTMLSelectElement>('retention');
retention.addEventListener('change', () => void action('set_number', { key: 'retention_days', value: Number(retention.value) }));
const language = byId<HTMLSelectElement>('speech-language');
language.addEventListener('change', () => void action('set_speech_language', { language: language.value }));
for (const [element, command] of Object.entries({
  'pause-listening': 'toggle_pause', 'add-folder': 'choose_folder',
  'remove-models': 'remove_models', signin: 'connect_chatgpt', 'refresh-news': 'refresh_news',
  'export-data': 'export_data', diagnostics: 'show_diagnostics',
})) {
  byId(element).addEventListener('click', () => void action(command));
}
byId('install-models').addEventListener('click', () => void action('install_models', { omnilingual: false }));
byId('install-tamil').addEventListener('click', () => void action('install_models', { omnilingual: true }));
byId('clear-data').addEventListener('click', () => {
  const category = byId<HTMLSelectElement>('clear-category').value;
  void action('clear_data', { category });
});
byId('open-status').addEventListener('click', () => dialog.showModal());
dialog.addEventListener('close', () => {
  if (current && !current.settings.setup_complete) void action('finish_onboarding');
});
function answer(allowed: boolean) {
  if (current?.consent) void action('answer_consent', { id: current.consent.id, allowed });
}
byId('approve-online').addEventListener('click', () => answer(true));
byId('reject-online').addEventListener('click', () => answer(false));
onlineDialog.addEventListener('cancel', () => answer(false));
document.addEventListener('visibilitychange', repaint);
reducedMotion.addEventListener('change', repaint);
new ResizeObserver(fit).observe(canvas);

async function connect() {
  try {
    await listen<Snapshot>('sana-state', event => render(event.payload));
    await new Promise<void>(resolve => requestAnimationFrame(() => resolve()));
    render(await invoke<Snapshot>('desktop_ready'));
  } catch {
    setPhase('unavailable');
  }
}

void connect();
