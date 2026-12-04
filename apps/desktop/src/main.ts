import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import './style.css';

type Phase = 'ready' | 'speaking' | 'speech-error' | 'unavailable';

const labels: Record<Phase, string> = {
  ready: 'Ready',
  speaking: 'Speaking',
  'speech-error': 'Windows speech unavailable',
  unavailable: 'Desktop connection unavailable',
};

const status = document.querySelector<HTMLParagraphElement>('#phase')!;
const dialog = document.querySelector<HTMLDialogElement>('dialog')!;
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

let phase: Phase = 'ready';
let frame = 0;
let lastFrameTime = 0;

function draw(now: number) {
  const size = canvas.width;
  const midpoint = size / 2;
  const tick = reducedMotion.matches ? 0 : now / 1000;
  const radius = size * (phase === 'speaking' ? 0.343 + 0.012 * Math.sin(tick * 9) : 0.326);
  const rotation = tick * 0.21;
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

document.querySelector('#open-status')!.addEventListener('click', () => dialog.showModal());
document.addEventListener('visibilitychange', repaint);
reducedMotion.addEventListener('change', repaint);
new ResizeObserver(fit).observe(canvas);

async function connect() {
  try {
    await listen<Phase>('sana-phase', event => setPhase(event.payload));
    await new Promise<void>(resolve => requestAnimationFrame(() => resolve()));
    await invoke('desktop_ready');
  } catch {
    setPhase('unavailable');
  }
}

void connect();
