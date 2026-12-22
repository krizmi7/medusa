/**
 * Qual imagem é a capa de um jogo da biblioteca. Vale para qualquer jogo, sem exceção por título.
 *
 * Ícone não é capa: o do .exe tem poucos pixels e, guardado no campo da capa, aparecia ampliado e
 * impedia a capa de verdade (Steam ou Wikipédia) de entrar depois. Sem capa, o cartão da biblioteca
 * mostra o ícone pequeno e nítido com o nome do jogo.
 */
export interface CoverFields {
  coverImageUrl?: string | null;
  libraryImageUrl?: string | null;
  iconUrl?: string | null;
}

const ICON_URL = /\/community_assets\/images\/apps\/|\.ico(?:[?#]|$)/i;

export function isIconImage(url: string | null | undefined, icons: (string | null | undefined)[] = []): boolean {
  return !!url && (url.startsWith("data:") || ICON_URL.test(url) || icons.includes(url));
}

/** Tira o ícone dos campos de capa (registros de versões anteriores também são corrigidos na leitura). */
export function dropIconCovers<T extends CoverFields>(assets: T, gameIcon?: string | null): T {
  const icons = [assets.iconUrl, gameIcon];
  const cover = isIconImage(assets.coverImageUrl, icons);
  const library = isIconImage(assets.libraryImageUrl, icons);
  if (!cover && !library) return assets;
  return { ...assets, ...(cover ? { coverImageUrl: null } : {}), ...(library ? { libraryImageUrl: "" } : {}) };
}

export interface FoundArt {
  /** Capa vertical. */
  portrait?: string | null;
  /** Imagem larga da loja. */
  wide?: string | null;
  hero?: string | null;
  logo?: string | null;
  icon?: string | null;
}

/**
 * Junta o que já existe com o que foi achado. Jogo recém-identificado (replace): valem as imagens
 * dele; senão, só completa o que falta.
 */
export function mergeArt<T extends CoverFields & { libraryHeroImageUrl?: string | null; logoImageUrl?: string | null }>(
  assets: T, found: FoundArt, { replace = false, gameIcon }: { replace?: boolean; gameIcon?: string | null } = {}
): T {
  const own = dropIconCovers(assets, gameIcon);
  const pick = (mine: string | null | undefined, theirs: string | null | undefined) => (replace ? theirs || mine : mine || theirs);
  return {
    ...own,
    // Um jogo novo sem capa vertical não herda a vertical do jogo anterior.
    coverImageUrl: (replace ? found.portrait : pick(own.coverImageUrl, found.portrait)) || null,
    libraryImageUrl: pick(own.libraryImageUrl, found.wide) || "",
    libraryHeroImageUrl: pick(own.libraryHeroImageUrl, found.hero) || "",
    logoImageUrl: pick(own.logoImageUrl, found.logo) || "",
    iconUrl: own.iconUrl || found.icon || null,
  };
}
