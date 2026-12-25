const fs = require("node:fs/promises");
const path = require("node:path");
const assert = require("node:assert/strict");
const { newEngine, graphOf, headOf, digestTree } = require("../../libre/cloud.cjs");
const { planRestore } = require("../../libre/save-files.cjs");
const YAML = require("yaml");

const project = path.resolve(__dirname, "../..");
const title = "Teste de save";
const game = { shop: "jogo", id: "セーブ-teste", title };
const args = {
  ludusavi: path.join(project, "ludusavi", "ludusavi.exe"),
  rclone: path.join(project, "libre", "rclone.exe"),
  parseYaml: YAML.parse,
};

async function main() {
  const scratch = process.env.HL_TEST_WORK || path.join(project, "..");
  const root = await fs.mkdtemp(path.join(scratch, "save-regressao-"));
  try {
    let lastOptions = null;
    async function device(name, choose, idle, rcloneClient = null) {
      const profile = path.join(root, name);
      const cfg = path.join(profile, "config");
      const documents = path.join(profile, "Docs");
      const saves = path.join(documents, "Teste");
      await fs.mkdir(cfg, { recursive: true });
      await fs.mkdir(saves, { recursive: true });
      await fs.writeFile(path.join(cfg, "manifest.yaml"), "{}");
      await fs.writeFile(path.join(cfg, "config.yaml"), JSON.stringify({ manifest: { enable: false }, customGames: [] }));
      const engine = newEngine({
        ...args, config: cfg, storage: path.join(profile, "store"), remote: path.join(root, "remote"),
        rcloneConfig: path.join(root, "test-rclone.conf"), roots: { documents, custom: saves },
        customFolder: saves, idle, rcloneClient,
        choose: choose && (options => { lastOptions = options.options; return choose(options); }),
        // Progresso fictício: o tamanho do texto do save (o real vem das regras de cada jogo).
        progressOf: async files => {
          const sizes = await Promise.all(files.map(file => fs.readFile(file.path, "utf8").then(text => text.length, () => 0)));
          return { score: Math.max(0, ...sizes), label: "teste" };
        },
        // Testa a lógica completa (sem a confirmação rápida de 2 min logo após sincronizar).
        freshMs: 0,
      });
      return {
        file: path.join(saves, "slot.dat"),
        recovery: path.join(profile, "store", game.shop + "-" + game.id),
        sync: (phase, revision) => engine.sync({ ...game, phase, revision }),
        put: contents => fs.writeFile(path.join(saves, "slot.dat"), contents),
        read: () => fs.readFile(path.join(saves, "slot.dat"), "utf8"),
      };
    }
    const a = await device("PC A");
    let choice;
    const b = await device("PC B", ({ heads }) => choice === "drive" ? heads[0].id : choice);
    await a.put("v1");
    assert.equal(await a.sync("after"), "enviado");
    assert.equal(await a.sync("after"), "em-dia");
    assert.equal(await b.sync("before"), "restaurado");
    assert.equal(await b.read(), "v1");
    assert.equal(await b.sync("after"), "em-dia");
    console.log("OK: detecção, envio, restauração em outra pasta e ausência de upload redundante");

    // Drive cheio: ler funciona, enviar não. A Medusa tenta de novo sozinha, e nenhuma tentativa pode ocupar o disco.
    const full = await device("PC cheio", undefined, undefined, {
      cli: async ([command]) => { if (command === "lsjson") return "[]"; throw Error("storageQuotaExceeded"); },
    });
    await full.put("v1");
    for (let i = 0; i < 3; i++) await assert.rejects(full.sync("after"), /storageQuotaExceeded/);
    assert.deepEqual(await fs.readdir(full.recovery), []);
    assert.equal(await full.read(), "v1");
    console.log("OK: envio que falha não deixa cópias no disco");

    const duplicate = await device("PC C");
    await duplicate.put("v1");
    assert.equal(await duplicate.sync("before"), "em-dia");
    assert.equal(await duplicate.sync("after"), "em-dia");

    await a.put("jogado no A");
    assert.equal(await a.sync("after"), "enviado");
    await b.put("jogado no B");
    // Desde a 4.0.1, ao FECHAR o jogo o conflito não é decidido: o save local fica intacto e a escolha
    // acontece na próxima abertura/sincronização manual (libre/cloud.cjs, fase "after" → "remoto-novo").
    assert.equal(await b.sync("after"), "remoto-novo");
    assert.equal(await b.sync("manual"), "adiado");
    assert.equal(await b.read(), "jogado no B");
    // A tela de escolha recebe as versões com data, tamanho e progresso.
    assert.ok(lastOptions && lastOptions.some(option => option.id === "local") && lastOptions.some(option => option.id !== "local"));
    for (const option of lastOptions) assert.ok(option.files >= 1 && option.bytes > 0 && option.progress?.score > 0);
    choice = "drive";
    assert.equal(await b.sync("manual"), "restaurado");
    assert.equal(await b.read(), "jogado no A");
    const recoveries = (await fs.readdir(b.recovery)).filter(dir => dir.startsWith("recovery-"));
    const recoveryData = await Promise.all(recoveries.map(name =>
      fs.readFile(path.join(b.recovery, name, "0"), "utf8").catch(() => null)));
    assert(recoveryData.includes("jogado no B"));
    console.log("OK: adiar conflito, escolher Drive e recuperar a versão substituída");

    await a.put("A seguinte");
    assert.equal(await a.sync("after"), "enviado");
    await b.put("B seguinte");
    choice = "local";
    assert.equal(await b.sync("manual"), "enviado");
    assert.equal(await a.sync("before"), "restaurado");
    assert.equal(await a.read(), "B seguinte");
    console.log("OK: escolher local e propagar a revisão resolvida");
    const playing = await device("Jogo aberto", undefined, () => false);
    await assert.rejects(playing.sync("manual"), /Feche o jogo/);

    const remote = path.join(root, "remote", game.shop + "-" + game.id);
    const directory = path.join(remote, "commits");
    const commits = await fs.readdir(directory);
    const head = headOf(commits);
    const alternate = "e".repeat(32);
    const alternatePayload = path.join(remote, "snapshots", alternate);
    await fs.cp(path.join(remote, "snapshots", head.id), alternatePayload, { recursive: true });
    const branch = [head.parents[0], alternate, await digestTree(alternatePayload)].join("_") + ".ok";
    await fs.writeFile(path.join(directory, branch), "");
    assert.equal(graphOf([...commits, branch]).heads.length, 2);
    choice = "local";
    assert.equal(await b.sync("manual"), "enviado");
    assert.equal(headOf(await fs.readdir(directory)).parents.length, 2);
    console.log("OK: duas revisões concorrentes são unidas sem apagar o histórico");

    // Importar do Drive: uma versão antiga escolhida vira a atual (sem apagar o histórico) e os outros
    // PCs passam a receber essa versão.
    const before = await fs.readdir(directory);
    const firstId = [...graphOf(before).commits.values()].find(commit => !commit.parents.length).id;
    assert.equal(await a.sync("restore", firstId), "restaurado");
    assert.equal(await a.read(), "v1");
    assert.equal((await fs.readdir(directory)).length, before.length + 1);
    assert.equal(await a.sync("after"), "em-dia");
    assert.equal(await b.sync("before"), "restaurado");
    assert.equal(await b.read(), "v1");
    await assert.rejects(a.sync("restore", "0".repeat(32)), /não existe mais/);
    console.log("OK: importar uma versão antiga do Drive e propagá-la");

    const sample = { files: [{ original: "C:\\Users\\Anterior\\Documents\\Jogo\\slot.bin", hash: "x" }], registry: null };
    assert.equal(planRestore(sample, { documents: "D:\\Docs" }, (_, rel) => rel === "Jogo\\slot.bin", new Set()).files[0].target, "D:\\Docs\\Jogo\\slot.bin");
    assert.throws(() => planRestore(sample, { documents: "D:\\Docs" }, () => false, new Set()), /Pasta local/);
    assert.throws(() => graphOf(["a".repeat(32)+"_"+"b".repeat(32)+"_"+"c".repeat(64)+".ok"]), /incompleto/);
    console.log("OK: backups antigos só restauram em pastas validadas e commits órfãos são bloqueados");
  } finally {
    if (path.dirname(path.resolve(root)) === path.resolve(scratch)) await fs.rm(root, { recursive: true, force: true });
  }
}

main().catch(error => { console.error(error); process.exitCode = 1; });

