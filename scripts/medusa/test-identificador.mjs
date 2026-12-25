// Medusa — o identificador de conquistas contra os traços de jogos reais. node scripts/medusa/test-identificador.mjs
import assert from "node:assert/strict";
import fs from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import { createRequire } from "node:module";
import { fileURLToPath, pathToFileURL } from "node:url";
import { KINDS } from "./fixtures/programa.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const root = path.resolve(here, "..", "..");
const esbuild = createRequire(path.join(root, "package.json"))("esbuild");
const work = await fs.mkdtemp(path.join(os.tmpdir(), "medusa-identificador-"));
process.env.MEDUSA_TESTE = path.join(work, "dados");
await fs.mkdir(process.env.MEDUSA_TESTE);

// O identificador de verdade; só o banco, a rede e as janelas são de mentira.
const silent = "{ log() {}, info() {}, warn() {}, error() {} }";
const nothing = "{ get: async () => undefined, put: async () => {}, values: () => ({ all: async () => [] }) }";
const fake = {
  electron: `export const shell = {}; export const app = { getPath: () => process.env.MEDUSA_TESTE, getVersion: () => "0" };`,
  "@main/level": `export const levelKeys = { game: (shop, id) => shop + ":" + id }; export const db = ${nothing}, gamesSublevel = ${nothing};
    export const gameAchievementsSublevel = { ...${nothing}, get: async () => ({ unlockedAchievements: Array.from({ length: globalThis.CASO.registradas ?? 0 }, (_, at) => ({ name: "ACH_" + at, unlockTime: 1, origin: "goldberg" })) }) };`,
  "../logger": `export const achievementsLogger = ${silent}, logger = ${silent};`,
  "./achievement-schema": `export const getAchievementSchema = async () => Array.from({ length: globalThis.CASO.conquistas ?? 0 }, (_, at) => ({ name: "ACH_" + at, displayName: "Conquista " + at, hidden: at === 0, percent: globalThis.CASO.semPorcentagem ? undefined : 90 - at }));
    export const hasNoAchievements = () => globalThis.CASO.conquistas === 0;`,
  "./merge-achievements": `export const mergeAchievements = async () => 0, notifyRenderer = async () => {}, recordProgress = async () => {}, askToRestart = async () => {}, tellProgressIsBack = () => {};`,
  "./local-achievements": `const no = () => null; export const ensureAutoConfig = no, ensureRecordConfig = no, getLocalConfig = no, markRecordChecked = no, recordCheckedAt = no, getLocalConfigAny = no, localSetupCandidate = no;`,
  "./save-progress": `export const findSaveProvider = () => null, detectableKeys = () => [], readSaveFiles = () => [], saveSignature = () => null;`,
  "../steam": `export const getSteamRunningApp = async () => null, getSteamUsersIds = async () => [], getSteamLocation = async () => null;`,
  "../game-windows": `export const windowKind = async () => null;`,
  "../wine": `export const Wine = { getEffectivePrefixPath: () => null };`,
  "../system-path": `export const SystemPath = { getPath: () => process.env.MEDUSA_TESTE };`,
};
const outfile = path.join(work, "identificador.mjs");
await esbuild.build({
  stdin: {
    contents: `export { diagnoseTracking, countQuietTime } from "./achievement-tracking";`,
    resolveDir: path.join(root, "src", "main", "services", "achievements"),
    loader: "ts",
  },
  tsconfig: path.join(root, "tsconfig.node.json"), bundle: true, format: "esm", platform: "node", outfile, logLevel: "error",
  plugins: [{
    name: "de-mentira",
    setup(build) {
      build.onResolve({ filter: /.*/ }, ({ path: name }) => (Object.hasOwn(fake, name) ? { path: name, namespace: "falso" } : null));
      build.onLoad({ filter: /.*/, namespace: "falso" }, ({ path: name }) => ({ contents: fake[name] }));
    },
  }],
});
const { diagnoseTracking, countQuietTime } = await import(pathToFileURL(outfile).href);

const { jogos } = JSON.parse(await fs.readFile(path.join(here, "fixtures", "jogos.json"), "utf8"));
let number = 0;
for (const caso of jogos) {
  globalThis.CASO = caso;
  const folder = path.join(work, `jogo-${++number}`);
  for (const [name, kind] of Object.entries(caso.arquivos)) {
    const file = path.join(folder, ...name.split("/"));
    await fs.mkdir(path.dirname(file), { recursive: true });
    await fs.writeFile(file, kind.startsWith("=") ? kind.slice(1) : KINDS[kind]());
  }
  const game = { shop: caso.loja ?? "steam", objectId: String(number), title: caso.nome, executablePath: caso.exe && path.join(folder, ...caso.exe.split("/")) };
  if (caso.silencio) await countQuietTime(game, caso.silencio * 60_000);
  const report = await diagnoseTracking(game);
  const answer = [report.situation, report.edition, report.receiver];
  assert.deepEqual(answer, [caso.situacao, caso.versao, caso.registra], `${caso.nome}: ${report.title} — ${report.detail}`);
  if (caso.explica) assert.ok(report.detail.includes(caso.explica), `${caso.nome}: ${report.detail}`);
  if (caso.titulo) assert.equal(report.title, caso.titulo, caso.nome);
  assert.ok(report.detail.length > 20 && report.detail.length < 260, `${caso.nome}: texto fora do tamanho`);
  console.log(`ok - ${caso.nome}: ${report.title}`);
}
await fs.rm(work, { recursive: true, force: true });
console.log(`${jogos.length} jogos OK`);
