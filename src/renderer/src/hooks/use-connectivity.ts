import { useEffect, useState } from "react";

/**
 * Estado da conexão com a internet (modo local quando false), compartilhado por toda a interface.
 * Quem decide é o processo principal (checagem periódica); aqui só se escuta.
 */
let current = true;
let initialized = false;
const subscribers = new Set<(online: boolean) => void>();

function ensureListening() {
  if (initialized) return;
  initialized = true;
  window.electron
    .getConnectivity()
    .then((online) => publish(online))
    .catch(() => {});
  window.electron.onConnectivityChange((online) => publish(online));
}

function publish(online: boolean) {
  if (online === current) return;
  current = online;
  subscribers.forEach((notify) => notify(online));
}

export function useConnectivity() {
  const [online, setOnline] = useState(current);

  useEffect(() => {
    ensureListening();
    setOnline(current);
    subscribers.add(setOnline);
    return () => {
      subscribers.delete(setOnline);
    };
  }, []);

  return online;
}
