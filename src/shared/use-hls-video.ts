import { useEffect, useRef } from "react";
import Hls from "hls.js";

interface UseHlsVideoOptions {
  videoSrc: string | undefined;
  videoType: string | undefined;
  autoplay?: boolean;
  muted?: boolean;
  loop?: boolean;
}

interface HlsVideoLogger {
  warn: (...args: unknown[]) => void;
  error: (...args: unknown[]) => void;
}

const defaultLogger: HlsVideoLogger = {
  warn: console.warn,
  error: console.error,
};

export function useHlsVideo(
  videoRef: React.RefObject<HTMLVideoElement>,
  { videoSrc, videoType, autoplay, muted, loop }: UseHlsVideoOptions,
  log: HlsVideoLogger = defaultLogger
) {
  const hlsRef = useRef<Hls | null>(null);

  useEffect(() => {
    const video = videoRef.current;
    if (!video || !videoSrc) return;

    const isHls = videoType === "application/x-mpegURL";

    if (!isHls) {
      return undefined;
    }

    if (Hls.isSupported()) {
      // A Medusa: trailers leves. Antes cada trailer da galeria baixava ~30 s em 1080p (e guardava
      // tudo o que já tinha tocado) — eram centenas de MB na memória e no decodificador de vídeo.
      // Agora: resolução limitada ao tamanho do player, buffer curto, e só o trailer que vai tocar
      // começa a baixar (os outros esperam o "play").
      const hls = new Hls({
        enableWorker: true,
        lowLatencyMode: false,
        autoStartLoad: !!autoplay,
        capLevelToPlayerSize: true,
        maxBufferLength: 12,
        maxMaxBufferLength: 24,
        maxBufferSize: 24 * 1000 * 1000,
        backBufferLength: 6,
      });
      let started = !!autoplay;
      const startOnPlay = () => {
        if (started) return;
        started = true;
        hls.startLoad();
      };
      video.addEventListener("play", startOnPlay);

      hlsRef.current = hls;

      hls.loadSource(videoSrc);
      hls.attachMedia(video);

      hls.on(Hls.Events.MANIFEST_PARSED, () => {
        if (autoplay) {
          video.play().catch((err) => {
            log.warn("Failed to autoplay HLS video:", err);
          });
        }
      });

      hls.on(Hls.Events.ERROR, (_event, data) => {
        if (data.fatal) {
          switch (data.type) {
            case Hls.ErrorTypes.NETWORK_ERROR:
              log.error("HLS network error, trying to recover");
              hls.startLoad();
              break;
            case Hls.ErrorTypes.MEDIA_ERROR:
              log.error("HLS media error, trying to recover");
              hls.recoverMediaError();
              break;
            default:
              log.error("HLS fatal error, destroying instance");
              hls.destroy();
              break;
          }
        }
      });

      return () => {
        video.removeEventListener("play", startOnPlay);
        hls.destroy();
        hlsRef.current = null;
        // Solta o buffer do elemento de vídeo na hora (não espera a coleta de lixo).
        video.removeAttribute("src");
        video.load();
      };
    } else if (video.canPlayType("application/vnd.apple.mpegurl")) {
      video.src = videoSrc;
      video.load();
      if (autoplay) {
        video.play().catch((err) => {
          log.warn("Failed to autoplay HLS video:", err);
        });
      }

      return () => {
        video.src = "";
      };
    }

    log.warn("HLS playback is not supported in this browser");
    return undefined;
  }, [videoRef, videoSrc, videoType, autoplay, muted, loop, log]);

  useEffect(() => {
    const video = videoRef.current;
    if (!video) return;

    if (muted !== undefined) {
      video.muted = muted;
    }
    if (loop !== undefined) {
      video.loop = loop;
    }
  }, [videoRef, muted, loop]);

  return hlsRef.current;
}
