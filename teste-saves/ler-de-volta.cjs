// O motor antigo, num PC novo, restaura o que a parte em Rust deixou em cada Drive de mentira (rust.sh test com MEDUSA_GUARDAR=1).
const fs = require("node:fs"), path = require("node:path");
const [libre, raiz] = [process.argv[2], path.join(process.argv[3], "rs")];
const { newEngine } = require(path.join(libre, "cloud.cjs")), wine = require(path.join(libre, "wine-space.cjs"));
const ler = (dir, base = dir, out = {}) => { for (const e of fs.existsSync(dir) ? fs.readdirSync(dir, { withFileTypes: true }) : []) { const p = path.join(dir, e.name); if (e.isDirectory()) ler(p, base, out); else out[path.relative(base, p)] = fs.readFileSync(p, "utf8"); } return out; };
const TIPOS = ["roaming", "local", "low", "documents", "savedGames", "publicDocuments", "programData", "install"];
(async () => {
  const conta = {};
  for (const n of fs.readdirSync(raiz)) {
    const drive = path.join(raiz, n, "drive"), novo = path.join(raiz, n, "novo");
    const nomes = fs.existsSync(path.join(drive, "x/commits")) ? fs.readdirSync(path.join(drive, "x/commits")) : [];
    if (!nomes.length) continue;
    // Todas as versões, uma a uma, em um PC limpo de cada vez.
    for (const id of nomes.map((x) => x.split("_")[1])) {
      fs.rmSync(novo, { recursive: true, force: true });
      const prefixo = path.join(novo, "p"), space = wine.createWineSpace(prefixo), pastas = { ...wine.wineRoots(prefixo), install: path.join(novo, "jogo") };
      fs.mkdirSync(pastas.install, { recursive: true });
      const roots = Object.fromEntries(TIPOS.map((t) => [t, space.toWindows(pastas[t])]));
      const real = (p) => p.replace(/^nuvem:\/jogo-x/, drive + "/x");
      const lista = () => Object.keys(ler(novo)).filter((p) => !p.startsWith("saves/")).map((p) => path.join(novo, p));
      const engine = newEngine({
        storage: path.join(novo, "saves"), remote: "nuvem:", parseYaml: JSON.parse, roots, allow: () => true, choose: async () => undefined,
        rcloneClient: { cli: async (args) => {
          const [c, a, b] = args.filter((x) => !x.startsWith("-"));
          if (c === "lsjson") return JSON.stringify((args.includes("-R") ? Object.keys(ler(real(a))) : fs.readdirSync(real(a))).map((p) => ({ Path: p, Name: path.basename(p), Size: fs.statSync(path.join(real(a), p)).size, ModTime: "2026-01-01T00:00:00Z" })));
          fs.cpSync(real(a), real(b), { recursive: true });
          return "";
        } },
        wine: { real: space.toReal, completeRoots: wine.completeRoots, snapshot: async (dir, t) => (fs.mkdirSync(dir, { recursive: true }), wine.writeSnapshot({ dir, title: "Jogo: O Teste?", files: [...lista(), ...t], space })) },
      });
      let r;
      // Nenhum arquivo é apagado do Drive de mentira: publicar a versão escolhida como atual faz parte.
      const antes = fs.readdirSync(path.join(drive, "x/commits"));
      try { r = await engine.sync({ shop: "jogo", id: "x", title: "Jogo: O Teste?", phase: "restore", revision: id }); } catch (e) { r = "ERRO " + e.message; }
      for (const x of fs.readdirSync(path.join(drive, "x/commits"))) if (!antes.includes(x)) fs.rmSync(path.join(drive, "x/commits", x));
      if (r === "restaurado") {
        const snap = Object.entries(ler(path.join(drive, "x/snapshots", id))).filter(([p]) => !/mapping\.yaml$|hydralivre\.json$/.test(p)).map(([, t]) => t).sort().join();
        const aqui = lista().map((p) => fs.readFileSync(p, "utf8")).sort().join();
        if (snap !== aqui) r = "DIFERENTE";
      }
      conta[r.slice(0, 80)] = (conta[r.slice(0, 80)] ?? 0) + 1;
    }
  }
  console.log(conta);
})();
