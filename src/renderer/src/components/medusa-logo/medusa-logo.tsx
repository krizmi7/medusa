import { useId } from "react";

/**
 * Marca do Medusa: rosto feminino emoldurado por cabelos-serpente, com olhos de pupila em fenda.
 * SVG inline (nítido em qualquer tamanho, sem requisição). Abaixo de 26px usa a versão compacta,
 * com menos serpentes e traços mais grossos, para continuar legível na barra e em ícones pequenos.
 */
export function MedusaLogo({
  size = 24,
  className,
  compact,
}: {
  size?: number;
  className?: string;
  compact?: boolean;
}) {
  const uid = useId().replace(/:/g, "");
  const grad = `url(#${uid}-g)`;
  const useCompact = compact ?? size < 26;
  return (
    <svg
      className={className}
      width={size}
      height={size}
      viewBox={useCompact ? "0 -2 64 64" : "0 -4 64 64"}
      aria-hidden="true"
      focusable="false"
    >
      <defs>
        <linearGradient id={`${uid}-g`} x1="0.2" y1="0" x2="0.8" y2="1">
          <stop offset="0" stopColor="#86f8cf" />
          <stop offset="1" stopColor="#14a37c" />
        </linearGradient>
      </defs>
      {useCompact ? (
        <>
      <g fill={grad}>
      <path d="M31 11.2C21.4 11.6 14.6 18.6 13.8 28.6C13.2 36.4 15.6 42 14.2 47.6C13.6 50 12 51.6 10.2 52.4C12.6 53.4 15.6 52.4 17 50C18.8 46.8 18 42.4 18.2 37.4C18.4 27.6 22.6 19.6 31 17.6Z"/>
      <path d="M33 11.2C42.6 11.6 49.4 18.6 50.2 28.6C50.8 36.4 48.4 42 49.8 47.6C50.4 50 52 51.6 53.8 52.4C51.4 53.4 48.4 52.4 47 50C45.2 46.8 46 42.4 45.8 37.4C45.6 27.6 41.4 19.6 33 17.6Z"/>
      <ellipse cx="9.4" cy="52.6" rx="2.6" ry="1.7" transform="rotate(-20 9.4 52.6)"/>
      <ellipse cx="54.6" cy="52.6" rx="2.6" ry="1.7" transform="rotate(20 54.6 52.6)"/>
      </g>
      <g fill="none" stroke={grad} strokeLinecap="round" strokeLinejoin="round">
      <path strokeWidth="3.4" d="M19.4 16.4C16.2 13.4 12 15.6 9.4 12.4C8 10.6 8.6 8.4 10.2 7.6"/>
      <path strokeWidth="3.4" d="M44.6 16.4C47.8 13.4 52 15.6 54.6 12.4C56 10.6 55.4 8.4 53.8 7.6"/>
      <path strokeWidth="2.3" d="M19.4 38.6C21 44.6 26 49.6 32 50.6C38 49.6 43 44.6 44.6 38.6"/>
      <path strokeWidth="2.5" d="M21.6 33.6C23.8 31.4 27.8 31.2 30.2 33.6M21.6 33.6L19.6 31.8"/>
      <path strokeWidth="2.5" d="M42.4 33.6C40.2 31.4 36.2 31.2 33.8 33.6M42.4 33.6L44.4 31.8"/>
      </g>
      <g fill="#7ff7cb">
      <ellipse cx="11.4" cy="6.8" rx="2.2" ry="1.5" transform="rotate(-30 11.4 6.8)"/>
      <ellipse cx="52.6" cy="6.8" rx="2.2" ry="1.5" transform="rotate(30 52.6 6.8)"/>
      <path d="M22 33.8C24.4 32.4 28 32.4 30.2 33.6C28.2 35.8 24.4 36 22 33.8Z"/>
      <path d="M42 33.8C39.6 32.4 36 32.4 33.8 33.6C35.8 35.8 39.6 36 42 33.8Z"/>
      <path d="M28.2 43.4C29.6 42.3 31 42.4 32 43.2C33 42.4 34.4 42.3 35.8 43.4C34.4 45.8 29.6 45.8 28.2 43.4Z"/>
      </g>
      <g fill="#04100c">
      <ellipse cx="26.2" cy="34" rx="0.85" ry="1.8"/>
      <ellipse cx="37.8" cy="34" rx="0.85" ry="1.8"/>
      <circle cx="8.6" cy="52.2" r="0.45"/>
      <circle cx="55.4" cy="52.2" r="0.45"/>
      </g>
        </>
      ) : (
        <>
      <g fill={grad}>
      <path d="M31 11.2C21.4 11.6 14.6 18.6 13.8 28.6C13.2 36.4 15.6 42 14.2 47.6C13.6 50 12 51.6 10.2 52.4C12.6 53.4 15.6 52.4 17 50C18.8 46.8 18 42.4 18.2 37.4C18.4 27.6 22.6 19.6 31 17.6Z"/>
      <path d="M33 11.2C42.6 11.6 49.4 18.6 50.2 28.6C50.8 36.4 48.4 42 49.8 47.6C50.4 50 52 51.6 53.8 52.4C51.4 53.4 48.4 52.4 47 50C45.2 46.8 46 42.4 45.8 37.4C45.6 27.6 41.4 19.6 33 17.6Z"/>
      <ellipse cx="9.4" cy="52.6" rx="2.6" ry="1.7" transform="rotate(-20 9.4 52.6)"/>
      <ellipse cx="54.6" cy="52.6" rx="2.6" ry="1.7" transform="rotate(20 54.6 52.6)"/>
      </g>
      <g fill="none" stroke={grad} strokeLinecap="round" strokeLinejoin="round">
      <path strokeWidth="2.6" d="M19.4 16.4C16.2 13.4 12 15.6 9.4 12.4C8 10.6 8.6 8.4 10.2 7.6"/>
      <path strokeWidth="2.6" d="M44.6 16.4C47.8 13.4 52 15.6 54.6 12.4C56 10.6 55.4 8.4 53.8 7.6"/>
      <path strokeWidth="2.5" d="M14.6 27.4C10.8 27 9.6 30.8 6 30.2C4.2 29.9 3.4 28.2 3.8 26.6"/>
      <path strokeWidth="2.5" d="M49.4 27.4C53.2 27 54.4 30.8 58 30.2C59.8 29.9 60.6 28.2 60.2 26.6"/>
      <path strokeWidth="2.5" d="M26.6 12.2C24.6 9 27.6 6.4 24.8 3.8"/>
      <path strokeWidth="2.5" d="M37.4 12.2C39.4 9 36.4 6.4 39.2 3.8"/>
      <path strokeWidth="1.7" d="M19.4 38.6C21 44.6 26 49.6 32 50.6C38 49.6 43 44.6 44.6 38.6"/>
      <path strokeWidth="1.9" d="M21.6 33.6C23.8 31.4 27.8 31.2 30.2 33.6M21.6 33.6L19.6 31.8"/>
      <path strokeWidth="1.9" d="M42.4 33.6C40.2 31.4 36.2 31.2 33.8 33.6M42.4 33.6L44.4 31.8"/>
      </g>
      <g fill="#7ff7cb">
      <ellipse cx="11.4" cy="6.8" rx="2.2" ry="1.5" transform="rotate(-30 11.4 6.8)"/>
      <ellipse cx="52.6" cy="6.8" rx="2.2" ry="1.5" transform="rotate(30 52.6 6.8)"/>
      <ellipse cx="4.4" cy="25.4" rx="2.1" ry="1.5" transform="rotate(-60 4.4 25.4)"/>
      <ellipse cx="59.6" cy="25.4" rx="2.1" ry="1.5" transform="rotate(60 59.6 25.4)"/>
      <ellipse cx="24.2" cy="3" rx="1.5" ry="2.1" transform="rotate(-35 24.2 3)"/>
      <ellipse cx="39.8" cy="3" rx="1.5" ry="2.1" transform="rotate(35 39.8 3)"/>
      <path d="M22 33.8C24.4 32.4 28 32.4 30.2 33.6C28.2 35.8 24.4 36 22 33.8Z"/>
      <path d="M42 33.8C39.6 32.4 36 32.4 33.8 33.6C35.8 35.8 39.6 36 42 33.8Z"/>
      <path d="M28.8 43.6C30 42.7 31.1 42.8 32 43.5C32.9 42.8 34 42.7 35.2 43.6C34 45.4 30 45.4 28.8 43.6Z"/>
      </g>
      <g fill="#04100c">
      <ellipse cx="26.2" cy="34" rx="0.55" ry="1.45"/>
      <ellipse cx="37.8" cy="34" rx="0.55" ry="1.45"/>
      <circle cx="8.6" cy="52.2" r="0.45"/>
      <circle cx="55.4" cy="52.2" r="0.45"/>
      </g>
        </>
      )}
    </svg>
  );
}
