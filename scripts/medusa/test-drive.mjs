// Medusa — erros do Google Drive: o que a pessoa vê, a renovação do acesso e o que volta a ser tentado. Também a
// percepção de executável novo, que faz as conquistas serem lidas sem reiniciar. Usa configurações inventadas, nunca
// a do usuário. node scripts/medusa/test-drive.mjs
import assert from "node:assert/strict";
import fs from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import { createRequire } from "node:module";
import { fileURLToPath, pathToFileURL } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..", "..");
const esbuild = createRequire(path.join(root, "package.json"))("esbuild");
const dir = await fs.mkdtemp(path.join(os.tmpdir(), "medusa-drive-"));
await esbuild.build({
  stdin: {
    contents: 'export * from "./drive-errors"; export * from "./achievements/unlocked-list";',
    resolveDir: path.join(root, "src/main/services"), loader: "ts",
  },
  bundle: true, format: "esm", platform: "node", outfile: path.join(dir, "alvo.mjs"), logLevel: "error",
  tsconfig: path.join(root, "tsconfig.node.json"),
});
const T = await import(pathToFileURL(path.join(dir, "alvo.mjs")).href);
const test = async (name, fn) => { await fn(); console.log("ok - " + name); };

const REFUSED = "couldn't find root directory ID: googleapi: Error 401: Request had invalid authentication credentials. Expected OAuth 2 access token, authError";
const failure = (text, code = 1) => Object.assign(Error(text), { code, stderr: text });
/** Um Drive que responde o que estiver na fila. */
const setup = (answers, renew = async () => true) => {
  const seen = [], notes = { renewals: 0, logs: 0, ran: 0 };
  const health = new T.DriveHealth((state) => seen.push(state.problem ?? state.status));
  const run = async () => { notes.ran++; const next = answers.shift(); if (next instanceof Error) throw next; return next; };
  const cli = T.guardDrive({ run, health, log: () => notes.logs++, renew: async () => { notes.renewals++; return renew(); } });
  return { cli, health, seen, notes };
};

await test("cada erro do Google vira o problema certo", () => {
  const cases = {
    reconectar: ['couldn\'t fetch token: oauth2: "invalid_grant" "Token has been expired or revoked."', "empty token found - please run rclone config reconnect"],
    acesso: [REFUSED],
    cheio: ["googleapi: Error 403: The user's Drive storage quota has been exceeded., storageQuotaExceeded"],
    limite: ["googleapi: Error 403: User Rate Limit Exceeded., userRateLimitExceeded", "googleapi: Error 429: Too many requests"],
    rede: ["dial tcp: lookup www.googleapis.com: no such host", "googleapi: Error 503: Service unavailable"],
    outro: ["algo que ninguém previu"],
  };
  for (const [problem, texts] of Object.entries(cases)) for (const text of texts) assert.equal(T.driveProblemOf(text), problem, text);
});
await test("acesso recusado: renova sozinha, repete e ninguém vê erro", async () => {
  const { cli, seen, notes } = setup([failure(REFUSED), "pasta/\n"]);
  assert.equal(await cli(["lsf", "pessoal:"]), "pasta/\n");
  assert.deepEqual([seen, notes.renewals, notes.ran], [["ok"], 1, 2]);
});
await test("se a renovação não resolver, o erro aparece explicado, e não se repete sem fim", async () => {
  const { cli, health, seen, notes } = setup([failure(REFUSED), failure(REFUSED)]);
  await assert.rejects(cli(["lsf", "pessoal:"]), (error) => {
    assert.ok(error instanceof T.DriveError && error.message === T.DRIVE_MESSAGES.acesso && error.detail.includes("401"));
    return true;
  });
  assert.deepEqual([seen, health.state.status, notes.ran, notes.logs], [["acesso"], "erro", 2, 1]);
});
await test("pasta que não existe não é erro do Drive, e chega igual a quem pediu", async () => {
  const missing = failure("directory not found", 3);
  const { cli, health } = setup([missing]);
  await assert.rejects(cli(["lsjson", "pessoal:x"]), (error) => error === missing);
  assert.equal(health.state.status, "ok");
});
await test("Drive cheio: ler continua funcionando, e só um envio apaga o aviso", async () => {
  const { cli, health } = setup([failure("storageQuotaExceeded"), "", "", ""]);
  await assert.rejects(cli(["copyto", "C:\\a", "pessoal:Medusa/a"]));
  await cli(["lsf", "pessoal:"]);
  await cli(["copyto", "pessoal:Medusa/a", "C:\\a"]);
  assert.equal(health.state.problem, "cheio");
  await cli(["copyto", "C:\\a", "pessoal:Medusa/a"]);
  assert.equal(health.state.status, "ok");
});
await test("renovar só troca a validade do acesso da conta da Medusa", () => {
  const token = (name) => `{"access_token":"${name}","token_type":"Bearer","refresh_token":"r-${name}","expiry":"2026-12-24T19:10:00-03:00"}`;
  for (const end of ["\n", "\r\n"]) {
    const conf = ["[outra]", "type = drive", `token = ${token("b")}`, "", "[pessoal]", "type = drive", "client_id = 1-a", `token = ${token("a")}`, "team_drive = ", "", "[mais]", "type = drive", `token = ${token("c")}`, ""].join(end);
    const fresh = T.withExpiredToken(conf);
    const [before, after] = [conf.split(end), fresh.split(end)];
    assert.deepEqual(after.filter((line, at) => line !== before[at]).length, 1);
    assert.deepEqual(JSON.parse(after[7].slice(8)), { ...JSON.parse(token("a")), expiry: "2001-01-01T00:00:00Z" });
  }
  for (const bad of ["", "[outra]\ntoken = {}\n", "[pessoal]\ntype = drive\n", '[pessoal]\ntoken = {"access_token":"a"}\n', "[pessoal]\ntoken = {quebrado}\n"]) assert.equal(T.withExpiredToken(bad), null);
});
await test("executável novo ou trocado é percebido uma vez; o que já estava ao abrir, não", () => {
  const watch = new T.InstallWatch();
  const game = (objectId, executablePath) => ({ shop: "steam", objectId, executablePath });
  const ids = (games) => watch.changed(games).map(({ objectId }) => objectId);
  assert.deepEqual(ids([game("1", "C:\\a.exe"), game("2", null)]), []);
  assert.deepEqual(ids([game("1", "C:\\a.exe"), game("2", "C:\\b.exe")]), ["2"]);
  assert.deepEqual(ids([game("1", "C:\\a.exe"), game("2", "C:\\b.exe")]), []);
  assert.deepEqual(ids([game("1", "D:\\a.exe"), game("2", null), game("3", "C:\\c.exe")]), ["1", "3"]);
});
await fs.rm(dir, { recursive: true, force: true });
