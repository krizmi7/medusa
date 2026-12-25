import { useEffect, useRef } from "react";

interface SerpentProgressProps {
  /** Até onde a serpente vai, de 0 a 1. */
  target: number;
  /** Ondulando; parada, ela se estica. */
  isMoving: boolean;
}

const FRAME_MS = 1000 / 40;
const STEP = 3;
const WAVE_LENGTH = 46;
const WAVE_HEIGHT = 5.5;
const HEAD = 5;
/** Espaço para a cabeça não sair da tela. */
const MARGIN = 9;

const colorOf = (element: Element, name: string) =>
  getComputedStyle(element).getPropertyValue(name).trim();

interface Pose {
  /** Posição da cabeça, de 0 a 1. */
  head: number;
  /** De 0 (esticada) a 1 (ondulando). */
  wave: number;
  time: number;
}

function paint(canvas: HTMLCanvasElement, pose: Pose) {
  const context = canvas.getContext("2d");
  const { clientWidth: width, clientHeight: height } = canvas;
  if (!context || !width) return;

  const scale = window.devicePixelRatio || 1;
  if (canvas.width !== Math.round(width * scale)) {
    canvas.width = Math.round(width * scale);
    canvas.height = Math.round(height * scale);
  }
  context.setTransform(scale, 0, 0, scale, 0, 0);
  context.clearRect(0, 0, width, height);

  const middle = height / 2;
  const end = MARGIN + pose.head * (width - MARGIN * 2);
  const accent = colorOf(canvas, "--mds-accent");

  // O caminho que falta.
  context.strokeStyle = colorOf(canvas, "--mds-line-strong");
  context.lineWidth = 2;
  context.beginPath();
  context.moveTo(Math.min(end + 14, width - 1), middle);
  context.lineTo(width - 1, middle);
  if (end + 14 < width - 1) context.stroke();

  // A cauda fica quase parada; a onda cresce até a cabeça.
  const heightAt = (x: number) => {
    const share = Math.min(1, x / Math.max(end, 60));
    const phase = (x / WAVE_LENGTH) * Math.PI * 2 - pose.time * 5;
    return middle + Math.sin(phase) * WAVE_HEIGHT * pose.wave * share;
  };

  // Um corpo só, que engrossa da cauda até a cabeça.
  const body = context.createLinearGradient(0, 0, end, 0);
  body.addColorStop(0, `color-mix(in srgb, ${accent} 15%, transparent)`);
  body.addColorStop(0.7, accent);
  context.fillStyle = body;
  context.beginPath();
  const halfAt = (x: number) => 0.5 + 1.9 * (x / end);
  for (let x = 0; x < end; x += STEP)
    context.lineTo(x, heightAt(x) - halfAt(x));
  context.lineTo(end, heightAt(end) - halfAt(end));
  context.lineTo(end, heightAt(end) + halfAt(end));
  for (let x = end; x > 0; x -= STEP)
    context.lineTo(x, heightAt(x) + halfAt(x));
  context.fill();

  context.save();
  context.translate(end, heightAt(end));
  context.rotate(Math.atan2(heightAt(end + 1) - heightAt(end - 1), 2));
  context.fillStyle = accent;
  context.beginPath();
  context.ellipse(1, 0, HEAD + 2, HEAD - 0.8, 0, 0, Math.PI * 2);
  context.fill();
  context.fillStyle = colorOf(canvas, "--mds-accent-ink");
  for (const side of [-1, 1]) {
    context.beginPath();
    context.arc(3.4, side * 1.9, 0.9, 0, Math.PI * 2);
    context.fill();
  }
  context.restore();
}

/** Progresso da abertura do jogo: a serpente anda conforme as etapas terminam. */
export function SerpentProgress({
  target,
  isMoving,
}: Readonly<SerpentProgressProps>) {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const poseRef = useRef<Pose>({ head: 0, wave: 1, time: 0 });

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const pose = poseRef.current;

    if (window.matchMedia("(prefers-reduced-motion: reduce)").matches) {
      Object.assign(pose, { head: target, wave: 0 });
      paint(canvas, pose);
      return;
    }

    let frame = 0;
    let last = 0;
    const tick = (now: number) => {
      const isSettled =
        !isMoving && pose.wave < 0.01 && Math.abs(target - pose.head) < 0.002;
      if (isSettled) {
        Object.assign(pose, { head: target, wave: 0 });
        paint(canvas, pose);
        return;
      }
      frame = requestAnimationFrame(tick);
      if (now - last < FRAME_MS - 2) return;

      const delta = Math.min(0.1, last ? (now - last) / 1000 : 0);
      last = now;
      pose.time += delta;
      pose.head +=
        (target - pose.head) * Math.min(1, delta * (isMoving ? 1.1 : 5));
      pose.wave += ((isMoving ? 1 : 0) - pose.wave) * Math.min(1, delta * 4);
      paint(canvas, pose);
    };
    frame = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(frame);
  }, [target, isMoving]);

  return (
    <canvas
      ref={canvasRef}
      className="game-launcher__serpent"
      aria-hidden="true"
    />
  );
}
