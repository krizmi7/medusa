// Sorteia situações, passa pelo motor antigo (libre/*.cjs) e grava o que aconteceu. O teste em Rust refaz tudo e compara.
//   node gerar.cjs <pasta libre> <pasta de trabalho> <quantas> <semente>
const fs = require("node:fs"), path = require("node:path"), crypto = require("node:crypto");
const [libre, raiz, quantas, semente] = [process.argv[2], process.argv[3], +process.argv[4], +(process.argv[5] || 1)];
const { newEngine } = require(path.join(libre, "cloud.cjs"));
const wine = require(path.join(libre, "wine-space.cjs"));
let s = semente;
const sorte = (n) => { s = (Math.imul(s, 1664525) + 1013904223) >>> 0; return Math.floor((s / 4294967296) * n); };
const um = (l) => l[sorte(l.length)];
const TITULO = "Jogo: O Teste?";
const ARQUIVOS = ["roaming:Jogo/save1.sav", "roaming:Jogo/save2.sav", "roaming:Jogo/Sub/Ação.dat", "documents:My Games/Jogo/perfil.ini", "install:saves/slot.sav", "install:jogo.cfg", "publicDocuments:Steam/RUNE/10/remote/n.sav"];
const PCS = [{ usuario: "steamuser", jogo: "Jogo" }, { usuario: "Joao", jogo: "Outra Pasta/Jogo" }, { usuario: "steamuser", jogo: "Jogos/Jogo 2" }];
const ler = (dir, base = dir, out = {}) => {
  for (const e of fs.existsSync(dir) ? fs.readdirSync(dir, { withFileTypes: true }) : []) {
    const p = path.join(dir, e.name);
    if (e.isDirectory()) ler(p, base, out); else out[path.relative(base, p)] = fs.readFileSync(p, "utf8");
  }
  return out;
};
const espera = (ms) => new Promise((r) => setTimeout(r, ms));

async function uma(n) {
  const mundo = path.join(raiz, "js", String(n));
  fs.rmSync(mundo, { recursive: true, force: true });
  const drive = path.join(mundo, "drive");
  fs.mkdirSync(drive, { recursive: true });
  const passos = [];
  const pcs = PCS.map((p, i) => {
    const prefixo = path.join(mundo, "pc" + i, "prefixo"), jogo = path.join(mundo, "pc" + i, p.jogo);
    fs.mkdirSync(path.join(prefixo, "drive_c/users", p.usuario), { recursive: true });
    fs.mkdirSync(path.join(prefixo, "drive_c/users/Public"), { recursive: true });
    fs.mkdirSync(jogo, { recursive: true });
    const r = wine.wineRoots(prefixo);
    return { prefixo, jogo, pastas: { ...r, install: jogo }, guardados: path.join(mundo, "pc" + i, "saves") };
  });
  const onde = (pc, a) => { const [t, r] = a.split(/:(.*)/s); return path.join(pcs[pc].pastas[t], r); };
  const total = n % 2 ? 4 + sorte(14) : 25 + sorte(50);
  for (let k = 0; k < total; k++) {
    const pc = sorte(3);
    const tipo = sorte(10);
    if (tipo < 4) {
      const a = um(ARQUIVOS), texto = "v" + sorte(6);
      fs.mkdirSync(path.dirname(onde(pc, a)), { recursive: true });
      fs.writeFileSync(onde(pc, a), texto);
      passos.push({ faz: "escreve", pc, arquivo: a, texto });
      continue;
    }
    if (tipo === 4) {
      const a = um(ARQUIVOS);
      fs.rmSync(onde(pc, a), { force: true });
      passos.push({ faz: "apaga", pc, arquivo: a });
      continue;
    }
    const fase = um(["before", "before", "after", "after", "manual", "restore"]);
    const escolha = um(["nada", "local", "remoto0", "remoto1"]);
    const recente = um([0, 0, 1e9]);
    let falha = sorte(5) === 0 ? 1 + sorte(6) : 0;
    const revisao = fase === "restore" && sorte(2) ? sorte(4) : -1;
    const abrirNoMeio = sorte(12) === 0;
    const { prefixo, pastas, guardados } = pcs[pc];
    const space = wine.createWineSpace(prefixo);
    const roots = {};
    for (const t of ["roaming", "local", "low", "documents", "savedGames", "publicDocuments", "programData", "install"]) roots[t] = space.toWindows(pastas[t]);
    let pedidos = 0, perguntas = 0;
    const etapas = [];
    const conteudo = (id) => { const c = ler(path.join(drive, "x/snapshots", id)); return JSON.stringify(Object.entries(c).filter(([p]) => !/mapping\.yaml$|hydralivre\.json$/.test(p)).map(([p, t]) => p.replace(/.*?(?=AppData|Documents|saves|jogo\.cfg|Steam)/, "") + "=" + t).sort()); };
    const cliente = { cli: async (args) => {
      if (++pedidos === falha) throw Object.assign(Error("Error 500"), { code: 1 });
      const real = (p) => p.replace(/^nuvem:/, drive + "/");
      const [c, a, b] = args.filter((x) => !x.startsWith("-"));
      if (c === "lsjson") {
        const d = real(a);
        if (!fs.existsSync(d)) throw Object.assign(Error("directory not found"), { code: 3 });
        const l = args.includes("-R") ? Object.keys(ler(d)) : fs.readdirSync(d);
        return JSON.stringify(l.map((p) => { const i = fs.statSync(path.join(d, p)); return { Path: p, Name: path.basename(p), Size: i.size, ModTime: i.mtime.toISOString() }; }));
      }
      if (c === "copy") { fs.cpSync(real(a), real(b), { recursive: true }); return ""; }
      if (c === "copyto") { fs.mkdirSync(path.dirname(real(b)), { recursive: true }); fs.copyFileSync(real(a), real(b)); return ""; }
      throw Error(c);
    } };
    let revision = null;
    const commits = () => (fs.existsSync(path.join(drive, "x/commits")) ? fs.readdirSync(path.join(drive, "x/commits")) : []);
    if (revisao >= 0) {
      const ids = commits().map((x) => x.split("_")[1]).sort((a, b) => (conteudo(a) < conteudo(b) ? -1 : conteudo(a) > conteudo(b) ? 1 : 0));
      // Com conteúdos iguais não dá para saber qual é qual nos dois lados.
      if (ids.length && new Set(ids.map(conteudo)).size === ids.length) revision = ids[revisao % ids.length];
    }
    if (revision) falha = 0;
    const passo = { faz: "sincroniza", pc, fase, escolha, recente, falha, revisao: revision ? conteudo(revision) : null, abrirNoMeio };
    let vezes = 0;
    const engine = newEngine({
      storage: guardados, remote: "nuvem:", rcloneClient: cliente, parseYaml: JSON.parse, roots, freshMs: recente,
      allow: (tipo, rel) => tipo !== "install" || rel.startsWith("saves"),
      idle: async () => !(abrirNoMeio && ++vezes > 1),
      onStep: (e) => etapas.push(e),
      choose: async ({ heads, options }) => {
        perguntas++;
        passo.opcoes = options.map((o) => [o.id === "local" ? "local" : conteudo(o.id), o.files, o.bytes]).sort((a, b) => (a[0] < b[0] ? -1 : 1));
        if (escolha === "nada") return undefined;
        if (escolha === "local") return options.some((o) => o.id === "local") ? "local" : undefined;
        const ids = heads.map((h) => h.id).sort((a, b) => (conteudo(a) < conteudo(b) ? -1 : 1));
        return ids[+escolha.slice(6) % ids.length];
      },
      wine: { real: space.toReal, completeRoots: wine.completeRoots, snapshot: async (dir, targets) => {
        fs.mkdirSync(dir, { recursive: true });
        const files = ARQUIVOS.map((a) => onde(pc, a)).filter((f) => fs.existsSync(f));
        return wine.writeSnapshot({ dir, title: TITULO, files: [...files, ...targets], space });
      } },
    });
    // O motor junta remote + "/" + loja-id; aqui o jogo é sempre "x".
    const antigo = cliente.cli;
    cliente.cli = (args) => antigo(args.map((a) => a.replace("nuvem:/jogo-x", "nuvem:x")));
    try { passo.deu = await engine.sync({ shop: "jogo", id: "x", title: TITULO, phase: fase, revision }); }
    catch (e) { passo.erro = String(e.message).split("\n")[0]; }
    passo.perguntas = perguntas;
    passo.etapas = etapas;
    passo.arquivos = Object.fromEntries(ARQUIVOS.map((a) => [a, fs.existsSync(onde(pc, a)) ? fs.readFileSync(onde(pc, a), "utf8") : null]));
    const nomes = commits();
    const pais = new Set(nomes.flatMap((x) => x.split("_")[0].split("+")));
    passo.versoes = nomes.length;
    passo.pontas = nomes.map((x) => x.split("_")[1]).filter((id) => !pais.has(id)).map(conteudo).sort();
    let base = null;
    try { base = JSON.parse(fs.readFileSync(path.join(guardados, "jogo-x/baseline.json"), "utf8")); } catch {}
    passo.comum = base && { chaves: base.keys, pendente: String(base.fingerprint).startsWith("pendente:"), de: conteudo(base.id), arquivos: base.files.length };
    passo.copias = fs.existsSync(path.join(guardados, "jogo-x")) ? fs.readdirSync(path.join(guardados, "jogo-x")).filter((x) => x.startsWith("recovery-")).length : 0;
    passos.push(passo);
  }
  fs.rmSync(mundo, { recursive: true, force: true });
  return passos;
}
(async () => {
  const casos = [], conta = {};
  for (let n = 0; n < quantas; n++) {
    const c = await uma(n);
    casos.push(c);
    for (const p of c) if (p.faz === "sincroniza") { const k = p.fase + " → " + (p.deu ?? "ERRO " + p.erro.slice(0, 40)); conta[k] = (conta[k] ?? 0) + 1; }
  }
  fs.writeFileSync(path.join(raiz, "casos.json"), JSON.stringify(casos));
  console.log(Object.entries(conta).sort((a, b) => b[1] - a[1]).map(([k, v]) => v + "  " + k).join("\n"));
})();
