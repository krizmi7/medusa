// Medusa — a chave do Drive vai por arquivo, a cópia da conexão antiga sai e as cópias de recuperação
// têm limite. Só usa arquivos fictícios. node scripts/medusa/test-seguranca-drive.cjs
const assert = require("node:assert/strict");
const crypto = require("node:crypto");
const { execFileSync } = require("node:child_process");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const { prepare, removeOldCopy } = require("../../libre/drive-config.cjs");
const { pruneRecoveries } = require("../../libre/cloud.cjs");

(async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "medusa-seguranca-"));
  try {
    const conf = path.join(dir, "rclone.conf");
    const next = path.join(dir, "novo.conf");
    const count = (text, part) => text.split(part).length - 1;

    await prepare(conf, next, "id-novo", "segredo-novo");
    assert.equal(count(fs.readFileSync(next, "utf8"), "[pessoal]"), 1);
    assert.equal(fs.existsSync(conf), false);

    const original = "[a]\r\ntype = local\r\n\r\n[pessoal]\r\ntype = drive\r\nclient_id = velho\r\ntoken = {\"x\":[1]}\r\n\r\n[pessoal2]\r\ntype = local\r\n";
    fs.writeFileSync(conf, original);
    await prepare(conf, next, "id-novo", "segredo-novo");
    const text = fs.readFileSync(next, "utf8");
    assert.equal(count(text, "[pessoal]"), 1);
    assert.ok(text.includes("[a]") && text.includes("[pessoal2]") && text.includes("segredo-novo"));
    assert.ok(!text.includes("velho") && !text.includes("token"));
    assert.equal(fs.readFileSync(conf, "utf8"), original);
    await assert.rejects(prepare(conf, next, "id\n[x]", "s"), /quebra de linha/);
    const local = path.resolve(__dirname, "..", "..", "libre", "rclone.exe");
    const rclone = process.env.MEDUSA_TESTE_RCLONE || (fs.existsSync(local) ? local : null);
    if (rclone) {
      const remotes = execFileSync(rclone, ["listremotes", "--config", next], { encoding: "utf8" }).split(/\s+/).filter(Boolean);
      assert.deepEqual(remotes.sort(), ["a:", "pessoal2:", "pessoal:"].sort());
    }
    fs.writeFileSync(conf, "RCLONE_ENCRYPT_V0:\nabc");
    await assert.rejects(prepare(conf, next, "i", "s"), /protegido por senha/);
    console.log("ok - troca só a [pessoal], pelo arquivo" + (rclone ? ", e o Rclone lê o resultado" : ""));

    fs.writeFileSync(conf + ".antes-do-assistente", "x");
    assert.equal(await removeOldCopy(conf), true);
    assert.equal(await removeOldCopy(conf), false);
    assert.ok(fs.existsSync(conf));
    console.log("ok - apaga só a cópia da conexão antiga");

    const root = path.join(dir, "jogo");
    const names = Array.from({ length: 8 }, () => "recovery-" + crypto.randomUUID());
    names.forEach((name, i) => {
      fs.mkdirSync(path.join(root, name), { recursive: true });
      fs.writeFileSync(path.join(root, name, "0"), String(i));
      fs.utimesSync(path.join(root, name), 1000 + i, 1000 + i);
    });
    fs.mkdirSync(path.join(root, "recovery-minha-copia"));
    fs.writeFileSync(path.join(root, "baseline.json"), "{}");
    await pruneRecoveries(root);
    assert.deepEqual(fs.readdirSync(root).sort(), [...names.slice(3), "recovery-minha-copia", "baseline.json"].sort());
    await pruneRecoveries(path.join(dir, "nao-existe"));
    console.log("ok - ficam as 5 cópias mais recentes e nada mais é apagado");
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
})().catch((error) => { console.error(error); process.exit(1); });
