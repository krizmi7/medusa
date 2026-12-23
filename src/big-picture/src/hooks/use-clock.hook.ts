import { locale } from "@shared/l";
import { useEffect, useState } from "react";

const format = () =>
  new Date().toLocaleTimeString(locale(), {
    hour: "2-digit",
    minute: "2-digit",
  });

export function useClock() {
  const [time, setTime] = useState(format);

  useEffect(() => {
    const timer = globalThis.window.setInterval(() => setTime(format()), 5000);
    return () => globalThis.window.clearInterval(timer);
  }, []);

  return time;
}
