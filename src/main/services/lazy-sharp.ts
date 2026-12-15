/**
 * sharp (libvips) é pesado: carrega bibliotecas nativas de imagem. Antes era importado na abertura
 * do app; agora só quando há uma imagem para tratar (ícone de atalho, foto de perfil).
 */
export const loadSharp = async () => (await import("sharp")).default;
