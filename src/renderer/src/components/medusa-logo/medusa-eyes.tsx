import { useId, useMemo } from "react";

/**
 * Emblema da Medusa com foco nos olhos (botão Início e banner dos Ajustes) — arte enviada pelo
 * usuário ("medusa-olhos.png"), redesenhada em vetor: pálpebra superior clara com ponta de
 * delineado, interior escuro com brilho esmeralda, íris com anel esmeralda, pupila de serpente,
 * brilho, sobrancelha arqueada e cílios. Fonte: /tmp/brand9/gen.py. Proporção ~5:1.
 */
const MARKUP = "<defs><radialGradient id=\"__ID__-g\" cx=\"0.5\" cy=\"0.5\" r=\"0.5\"><stop offset=\"0\" stop-color=\"#1f9c76\" stop-opacity=\"0.9\"/><stop offset=\"0.5\" stop-color=\"#17654f\" stop-opacity=\"0.45\"/><stop offset=\"1\" stop-color=\"#0f3d30\" stop-opacity=\"0\"/></radialGradient><linearGradient id=\"__ID__-b\" x1=\"0\" y1=\"0\" x2=\"1\" y2=\"0\"><stop offset=\"0\" stop-color=\"#7f8f89\"/><stop offset=\"1\" stop-color=\"#f4f8f6\"/></linearGradient><linearGradient id=\"__ID__-w\" x1=\"0\" y1=\"0\" x2=\"1\" y2=\"0.3\"><stop offset=\"0\" stop-color=\"#f6faf8\"/><stop offset=\"1\" stop-color=\"#c9d3cf\"/></linearGradient><radialGradient id=\"__ID__-ir\" cx=\"0.42\" cy=\"0.4\" r=\"0.62\"><stop offset=\"0\" stop-color=\"#ffffff\"/><stop offset=\"0.5\" stop-color=\"#e8eeeb\"/><stop offset=\"1\" stop-color=\"#97a49f\"/></radialGradient><clipPath id=\"__ID__-ec\"><path d=\"M160 208C230 160 330 140 400 150C470 160 520 200 556 236C470 262 360 272 290 262C230 252 190 232 160 208Z\"/></clipPath></defs><g><ellipse cx=\"320\" cy=\"198\" rx=\"285\" ry=\"100\" fill=\"url(#__ID__-g)\"/><path d=\"M160 208C230 160 330 140 400 150C470 160 520 200 556 236C470 262 360 272 290 262C230 252 190 232 160 208Z\" fill=\"#1a221f\"/><g clip-path=\"url(#__ID__-ec)\"><circle cx=\"365\" cy=\"205\" r=\"82\" fill=\"url(#__ID__-ir)\" stroke=\"#2fd39a\" stroke-width=\"8\"/><path d=\"M365 148C386 180 386 236 365 268C344 236 344 180 365 148Z\" fill=\"#050807\"/><circle cx=\"393\" cy=\"184\" r=\"11\" fill=\"#ffffff\"/></g><path d=\"M30 136C150 128 330 118 450 140C502 152 536 190 560 238C520 200 470 166 400 152C330 140 240 154 158 207C120 172 80 150 30 140Z\" fill=\"url(#__ID__-w)\"/><path d=\"M165 213C230 250 330 268 420 260C480 255 520 248 540 240\" fill=\"none\" stroke=\"#6c7a75\" stroke-width=\"8\" stroke-linecap=\"round\"/><path d=\"M102 66C200 40 330 34 420 54C470 64 500 74 515 84\" fill=\"none\" stroke=\"url(#__ID__-b)\" stroke-width=\"9\" stroke-linecap=\"round\"/><g fill=\"none\" stroke=\"#dfe7e3\" stroke-width=\"5\" stroke-linecap=\"round\"><path d=\"M38 118C55 114 70 120 80 131\"/><path d=\"M90 97C110 104 124 117 131 131\"/><path d=\"M156 86C170 96 180 112 184 130\"/></g></g><g transform=\"matrix(-1 0 0 1 1320 0)\"><ellipse cx=\"320\" cy=\"198\" rx=\"285\" ry=\"100\" fill=\"url(#__ID__-g)\"/><path d=\"M160 208C230 160 330 140 400 150C470 160 520 200 556 236C470 262 360 272 290 262C230 252 190 232 160 208Z\" fill=\"#1a221f\"/><g clip-path=\"url(#__ID__-ec)\"><circle cx=\"365\" cy=\"205\" r=\"82\" fill=\"url(#__ID__-ir)\" stroke=\"#2fd39a\" stroke-width=\"8\"/><path d=\"M365 148C386 180 386 236 365 268C344 236 344 180 365 148Z\" fill=\"#050807\"/><circle cx=\"393\" cy=\"184\" r=\"11\" fill=\"#ffffff\"/></g><path d=\"M30 136C150 128 330 118 450 140C502 152 536 190 560 238C520 200 470 166 400 152C330 140 240 154 158 207C120 172 80 150 30 140Z\" fill=\"url(#__ID__-w)\"/><path d=\"M165 213C230 250 330 268 420 260C480 255 520 248 540 240\" fill=\"none\" stroke=\"#6c7a75\" stroke-width=\"8\" stroke-linecap=\"round\"/><path d=\"M102 66C200 40 330 34 420 54C470 64 500 74 515 84\" fill=\"none\" stroke=\"url(#__ID__-b)\" stroke-width=\"9\" stroke-linecap=\"round\"/><g fill=\"none\" stroke=\"#dfe7e3\" stroke-width=\"5\" stroke-linecap=\"round\"><path d=\"M38 118C55 114 70 120 80 131\"/><path d=\"M90 97C110 104 124 117 131 131\"/><path d=\"M156 86C170 96 180 112 184 130\"/></g></g>";

export function MedusaEyes({ height = 34, className }: { height?: number; className?: string }) {
  const uid = useId().replace(/:/g, "");
  // Ids próprios por instância (o emblema aparece mais de uma vez na tela).
  const html = useMemo(() => MARKUP.split("__ID__").join(`mds${uid}`), [uid]);
  return (
    <svg
      className={className}
      width={(height * 1320) / 265}
      height={height}
      viewBox="0 25 1320 265"
      aria-hidden="true"
      focusable="false"
      dangerouslySetInnerHTML={{ __html: html }}
    />
  );
}
