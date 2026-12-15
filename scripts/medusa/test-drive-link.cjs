// Recados entre a Medusa e o Assistente do Google Drive (libre/drive-link.cjs).
const assert = require("node:assert");
const fs = require("node:fs/promises");
const os = require("node:os");
const path = require("node:path");
const link = require("../../libre/drive-link.cjs");

(async () => {
  const dir = await fs.mkdtemp(path.join(os.tmpdir(), "medusa-drive-link-"));
  const data = path.join(dir, "libre");
  const status = path.join(data, "drive-estado.json");
  const request = path.join(data, "drive-ligar.json");
  try {
    assert.equal(await link.pendingRequest(data), false, "sem pasta = sem pedido");
    assert.equal(await link.writeStatus(data, false), true, "primeira gravação");
    assert.equal(JSON.parse(await fs.readFile(status, "utf8")).ligado, false);
    assert.equal(await link.writeStatus(data, false), false, "sem mudança, não regrava");
    assert.equal(await link.writeStatus(data, true), true);
    // O assistente procura exatamente este trecho (Assistente.Core.cs, DriveOption).
    assert.match(await fs.readFile(status, "utf8"), /"ligado"\s*:\s*true/);
    // Texto exato gravado pelo assistente (AskToEnable).
    await fs.writeFile(request, '{"versao":1,"ligar":true}');
    assert.equal(await link.pendingRequest(data), true, "pedido do assistente reconhecido");
    await link.clearRequest(data);
    await link.clearRequest(data); // apagar de novo não dá erro
    assert.equal(await link.pendingRequest(data), false);
    await fs.writeFile(request, '{"ligar":');
    assert.equal(await link.pendingRequest(data), false, "arquivo cortado é ignorado");
    assert.deepEqual((await fs.readdir(data)).sort(), ["drive-estado.json", "drive-ligar.json"], "sem temporários");
    console.log("OK drive-link");
  } finally {
    await fs.rm(dir, { recursive: true, force: true });
  }
})().catch((error) => { console.error(error); process.exit(1); });
