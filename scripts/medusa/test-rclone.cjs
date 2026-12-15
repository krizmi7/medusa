// Medusa — o Rclone em segundo plano aceita a senha por variável de ambiente e recusa quem não a tem.
// Usa uma configuração vazia, nunca a do usuário. node scripts/medusa/test-rclone.cjs
const assert = require("node:assert/strict");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const { createRclone } = require("../../libre/rclone-rc.cjs");

const rclone = path.resolve(__dirname, "..", "..", "libre", "rclone.exe");
if (!fs.existsSync(rclone)) {
  console.log("pulado: rclone.exe não encontrado");
  process.exit(0);
}
(async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "medusa-rclone-"));
  let port = 0;
  const rc = createRclone({ rclone, config: path.join(dir, "vazio.conf"), log: (text) => (port = Number(/(\d+)$/.exec(text)?.[1] ?? port)) });
  try {
    const version = await rc.call("core/version", {});
    assert.match(version.version, /^v\d/);
    const refused = await fetch(`http://127.0.0.1:${port}/config/listremotes`, { method: "POST" });
    assert.equal(refused.status, 401);
    console.log("ok - com a senha responde, sem a senha recusa (401)");
  } finally {
    rc.stop();
    await new Promise((resolve) => setTimeout(resolve, 500));
    fs.rmSync(dir, { recursive: true, force: true });
  }
})().catch((error) => { console.error(error); process.exit(1); });
