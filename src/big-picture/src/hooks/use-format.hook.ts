import { ln, locale } from "@shared/l";
import { useCallback, useMemo } from "react";

export const MAX_MINUTES_TO_SHOW_IN_PLAYTIME = 120;

export function useFormat() {
  const numberFormatter = useMemo(() => {
    return new Intl.NumberFormat(locale(), {
      maximumFractionDigits: 0,
    });
  }, []);

  const compactNumberFormatter = useMemo(() => {
    return new Intl.NumberFormat(locale(), {
      maximumFractionDigits: 0,
      notation: "compact",
    });
  }, []);

  const formatPlayTime = useCallback((playTimeInSeconds: number) => {
    const minutes = playTimeInSeconds / 60;

    if (minutes < MAX_MINUTES_TO_SHOW_IN_PLAYTIME) {
      return ln(Math.round(minutes), "{{count}} minuto", "{{count}} minutos");
    }

    const hours = minutes / 60;
    return ln(Math.round(hours), "{{count}} hora", "{{count}} horas");
  }, []);

  return {
    formatNumber: numberFormatter.format,
    formatCompactNumber: compactNumberFormatter.format,
    formatPlayTime,
  };
}
