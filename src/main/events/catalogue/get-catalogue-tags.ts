import { registerEvent } from "../register-event";
import { activeSources, steamTagNames, store } from "@main/services/libre-runtime";

/**
 * Filtro "Tags" do catálogo, sem servidor: as tags da Steam (no idioma do app) que aparecem nos
 * jogos das fontes instaladas, das mais comuns para as menos comuns. Formato do Hydra: nome → id.
 */
const getCatalogueTags = async (_event: Electron.IpcMainInvokeEvent) => {
  const names = await steamTagNames();
  const catalogue = await store.catalogue(await activeSources());
  const counts = catalogue.tagCounts() as Map<number, number>;
  const out: Record<string, number> = {};
  for (const [tag] of [...counts].filter(([, count]) => count >= 3).sort((a, b) => b[1] - a[1]).slice(0, 250)) {
    const name = names.get(tag);
    if (name && !(name in out)) out[name] = tag;
  }
  return out;
};

registerEvent("getCatalogueTags", getCatalogueTags);
