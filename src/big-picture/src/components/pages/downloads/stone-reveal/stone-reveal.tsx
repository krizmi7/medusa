import { useEffect, useRef, useState } from "react";
import {
  createStoneScene,
  StoneRevealPainter,
  type StoneRevealStatus,
} from "./draw";
import "./stone-reveal.scss";

interface StoneRevealProps {
  imageUrl: string | null;
  /** De 0 a 1. */
  progress: number;
  status: StoneRevealStatus;
  onLoad?: () => void;
  onError?: () => void;
}

const MAX_WIDTH = 1600;
const FRAME_MS = 1000 / 30;

function clampProgress(progress: number) {
  return Number.isFinite(progress) ? Math.min(1, Math.max(0, progress)) : 0;
}

/** A arte do jogo petrificada: a serpente devolve a cor dela conforme o download avança. */
export function StoneReveal({
  imageUrl,
  progress,
  status,
  onLoad,
  onError,
}: Readonly<StoneRevealProps>) {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const [image, setImage] = useState<HTMLImageElement | null>(null);
  const [size, setSize] = useState({ width: 0, height: 0 });
  const callbacksRef = useRef({ onLoad, onError });
  callbacksRef.current = { onLoad, onError };
  const shownRef = useRef<number | null>(null);
  const targetRef = useRef(0);
  const target = clampProgress(progress);
  targetRef.current = target;

  useEffect(() => {
    setImage(null);
    if (!imageUrl) return;

    const nextImage = new Image();
    let isCurrent = true;
    nextImage.onload = () => {
      if (!isCurrent) return;
      setImage(nextImage);
      callbacksRef.current.onLoad?.();
    };
    nextImage.onerror = () => {
      if (isCurrent) callbacksRef.current.onError?.();
    };
    nextImage.src = imageUrl;

    return () => {
      isCurrent = false;
    };
  }, [imageUrl]);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;

    const observer = new ResizeObserver(([entry]) => {
      const { width, height } = entry.contentRect;
      if (!width || !height) return;

      const scale = Math.min(1, MAX_WIDTH / width);
      setSize({
        width: Math.round(width * scale),
        height: Math.round(height * scale),
      });
    });
    observer.observe(canvas);

    return () => observer.disconnect();
  }, []);

  // Parada, a cena só é refeita quando o progresso muda.
  const isMoving = status === "active" || status === "extracting";
  const stillProgress = isMoving ? null : target;

  useEffect(() => {
    const canvas = canvasRef.current;
    const context = canvas?.getContext("2d");
    if (!canvas || !context || !size.width) return;

    canvas.width = size.width;
    canvas.height = size.height;

    const painter = new StoneRevealPainter(
      context,
      createStoneScene(image, size.width, size.height)
    );
    const isStill =
      !isMoving ||
      globalThis.matchMedia("(prefers-reduced-motion: reduce)").matches;

    if (isStill) {
      shownRef.current = targetRef.current;
      painter.paint(targetRef.current, 0, 0, status);
      if (!isMoving) return;

      const timer = globalThis.setInterval(
        () => painter.paint(targetRef.current, 0, 0, status),
        1000
      );
      return () => globalThis.clearInterval(timer);
    }

    let frame = 0;
    let last = 0;
    const tick = (now: number) => {
      frame = globalThis.requestAnimationFrame(tick);
      if (now - last < FRAME_MS - 2) return;

      const delta = Math.min(0.1, last ? (now - last) / 1000 : 0);
      last = now;
      const shown = shownRef.current ?? targetRef.current;
      shownRef.current =
        shown + (targetRef.current - shown) * Math.min(1, delta * 2.5);
      painter.paint(shownRef.current, now / 1000, delta, status);
    };
    frame = globalThis.requestAnimationFrame(tick);

    return () => globalThis.cancelAnimationFrame(frame);
  }, [image, isMoving, size, status, stillProgress]);

  return <canvas ref={canvasRef} className="stone-reveal" aria-hidden="true" />;
}
