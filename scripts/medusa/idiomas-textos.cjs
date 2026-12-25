/** Lê o código e lista os textos próprios da Medusa que precisam de tradução (usado por test-idiomas.cjs). */
const fs = require("node:fs");
const path = require("node:path");
const ts = require("typescript");

const root = path.resolve(__dirname, "../..");
const walk = (dir) =>
  fs.readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) return /node_modules|locales|component-lab/.test(full) ? [] : walk(full);
    return /\.(tsx?|cjs)$/.test(entry.name) && !entry.name.endsWith(".d.ts") ? [full] : [];
  });
const parse = (file) =>
  ts.createSourceFile(file, fs.readFileSync(file, "utf8"), ts.ScriptTarget.Latest, true, file.endsWith("x") ? ts.ScriptKind.TSX : undefined);
const rel = (file) => path.relative(root, file).replaceAll("\\", "/");
const PORTUGUESE =
  /[ãõçáéíóúâêô]|\b(jogo|jogos|para|com|uma?|dos?|das?|de|em|por|seu|sua|este|esta|nenhum|nenhuma|todos|todas|mais|arquivo|pasta|escolha|voltar|cancelar|ajustes|biblioteca|conquistas|jogar|remover|limpar|sair|jogado|carregando|mostrar)\b/i;
const FUNCTIONS = new Set(["l", "ln", "msg", "lx"]);

/** Textos marcados com l(), ln(), lx() e msg() na interface e nos serviços. */
function markedTexts() {
  const found = new Map();
  for (const file of [...walk(path.join(root, "src/renderer/src")), ...walk(path.join(root, "src/big-picture/src")), ...walk(path.join(root, "src/main"))]) {
    const source = parse(file);
    const strings = (node) => {
      if (ts.isStringLiteralLike(node)) found.set(node.text, rel(file));
      // Só o texto: condições (a === "b") e índices não entram.
      else if (ts.isConditionalExpression(node)) [node.whenTrue, node.whenFalse].forEach(strings);
      else if (ts.isBinaryExpression(node) && ["??", "||"].includes(node.operatorToken.getText())) [node.left, node.right].forEach(strings);
      else if (ts.isParenthesizedExpression(node)) strings(node.expression);
    };
    const visit = (node) => {
      if (ts.isCallExpression(node) && FUNCTIONS.has(node.expression.getText())) {
        const name = node.expression.getText();
        (name === "ln" ? node.arguments.slice(1, 3) : node.arguments.slice(0, 1)).forEach(strings);
      }
      ts.forEachChild(node, visit);
    };
    visit(source);
  }
  return found;
}

/** Vários valores no mesmo texto: {{v1}}, {{v2}}… */
const number = (text) => {
  let index = 0;
  return text.replace(/\{\{v\}\}/g, () => `{{v${++index}}}`);
};

const render = (node) => {
  if (ts.isStringLiteralLike(node)) return node.text;
  if (ts.isTemplateExpression(node)) return node.head.text + node.templateSpans.map((span) => "{{v}}" + span.literal.text).join("");
  if (ts.isBinaryExpression(node) && node.operatorToken.kind === ts.SyntaxKind.PlusToken) return render(node.left) + render(node.right);
  return "{{v}}";
};

/** Mensagens montadas em pedaços ou guardadas em tabelas, que a leitura do código não junta sozinha. */
const COMPOSED = [
  "Pronto — falta a primeira conquista",
  "Steam (cache da biblioteca)",
  "Versão principal",
  "A separação automática de saves funciona no Windows.",
  "Pasta de saves desconhecida: escolha-a em Opções → Saves para separar o progresso de cada versão.",
  "O substituto não está disponível nesta instalação da Medusa.",
  "Mesmo com o substituto o erro apareceu: o jogo pode ter sido aberto fora da Medusa ou pedir algo que o substituto ainda não responde.",
  "Abra o jogo pela Medusa para usar o substituto.",
  "A Medusa não achou este jogo na Steam. Procurou por {{v1}}. Ele pode não estar à venda na Steam ou ter outro nome lá. Se você renomear o jogo com o nome da loja, a Medusa procura de novo sozinha.",
  "Jogos de mesmo nome na Steam foram descartados por serem bem mais novos que o executável: {{v1}}.",
  "lançado em {{v1}}, o .exe é de {{v2}}",
  "nenhum nome legível",
  "nome do jogo na biblioteca",
  "dados internos do .exe",
  "pasta do jogo",
  "nome do .exe",
  "Os dados deste jogo estão criptografados, então a Medusa não consegue ligar as conquistas aos eventos dele.",
  "Não é um jogo do RPG Maker com dados legíveis.",
  "O Client ID não está no formato do Google (números-letras.apps.googleusercontent.com). Use o arquivo .json da chave.",
  "O Client secret não está no formato do Google (começa com GOCSPX-, sem aspas nem vírgulas). Use o arquivo .json da chave.",
  "RPG Maker {{v1}}: arquivos Save*.{{v2}}",
  "Ajuste desconhecido.",
  "Imagem vazia ou grande demais",
  "Fonte maior que 64 MiB",
  "Conflito entre dispositivos.",
  "Backup remoto incompleto ou corrompido.",
  "O envio ao Google Drive ficou incompleto ({{v1}}). Nada foi marcado como enviado.",
  "arquivos a mais",
];

/** Mensagens que os serviços escrevem em português e a tela traduz ao mostrar (lmsg). */
function serviceMessages() {
  const found = new Map();
  const FIELDS = /^(reason|detail|title|label|message|log|note|description)$/;
  for (const file of [...walk(path.join(root, "src/main")), ...walk(path.join(root, "libre"))]) {
    if (/\.d\.ts$/.test(file)) continue;
    const source = parse(file);
    const add = (node) => {
      if (ts.isConditionalExpression(node)) return [node.whenTrue, node.whenFalse].forEach(add);
      if (ts.isParenthesizedExpression(node)) return add(node.expression);
      if (ts.isBinaryExpression(node) && ["??", "||"].includes(node.operatorToken.getText())) return [node.left, node.right].forEach(add);
      if (!ts.isStringLiteralLike(node) && !ts.isTemplateExpression(node) && !ts.isBinaryExpression(node)) return;
      const text = render(node).replace(/(\{\{v\}\})+/g, "{{v}}");
      const fixed = text.replaceAll("{{v}}", "").trim();
      // "Marshal: …" é detalhe interno da leitura de saves: só aparece no registro.
      if (PORTUGUESE.test(fixed) && fixed.length > 3 && !fixed.startsWith("Marshal:")) found.set(number(text), rel(file));
    };
    const visit = (node) => {
      if (ts.isCallExpression(node) || ts.isNewExpression(node)) {
        const name = node.expression.getText();
        if (/(^|\.)(Error|fail)$/.test(name) && node.arguments?.[0]) add(node.arguments[0]);
        if (/(problems|changes|notes)\.push$/.test(name)) add(node.arguments[0]);
        if (/^fromLocator$/.test(name)) node.arguments.forEach(add);
      }
      if (ts.isPropertyAssignment(node) && FIELDS.test(node.name.getText())) add(node.initializer);
      if (ts.isPropertyAssignment(node) && node.name.getText() === "steps" && ts.isArrayLiteralExpression(node.initializer)) node.initializer.elements.forEach(add);
      if (ts.isBinaryExpression(node) && node.operatorToken.kind === ts.SyntaxKind.EqualsToken && /\.(reason|detail|title|label|message)$/.test(node.left.getText())) add(node.right);
      ts.forEachChild(node, visit);
    };
    visit(source);
  }
  const rules = JSON.parse(fs.readFileSync(path.join(root, "libre/compat/rules.json"), "utf8"));
  for (const item of [...rules.tools, ...rules.fixes, ...rules.issues])
    for (const field of ["label", "title", "description", "detail"])
      if (item[field] && PORTUGUESE.test(item[field])) found.set(item[field].replace(/\$1/g, "{{v1}}"), "libre/compat/rules.json");
  for (const text of COMPOSED) if (!found.has(text)) found.set(text, "montada em pedaços");
  return found;
}

/** Textos em português que ficaram fora da tradução na interface. */
function looseTexts() {
  const found = [];
  const attributes = new Set(["title", "aria-label", "placeholder", "alt", "label", "description", "hint"]);
  for (const file of [...walk(path.join(root, "src/renderer/src")), ...walk(path.join(root, "src/big-picture/src"))]) {
    const source = parse(file);
    const visit = (node) => {
      let text = null;
      if (ts.isJsxText(node)) text = node.text;
      else if (ts.isTemplateExpression(node)) text = render(node).replaceAll("{{v}}", " ");
      else if (ts.isStringLiteralLike(node) && !ts.isImportDeclaration(node.parent) && !ts.isLiteralTypeNode(node.parent)) {
        const attribute = ts.isJsxAttribute(node.parent) ? node.parent.name.getText() : null;
        if (attribute ? attributes.has(attribute) : /[ A-ZÀ-Ú]|[ãõçáéíóú]/.test(node.text)) text = node.text;
      }
      if (text && PORTUGUESE.test(text) && !/__|--|https?:|^[a-z -]+$/.test(text)) {
        let marked = false;
        for (let p = node.parent; p && !ts.isBlock(p) && !ts.isJsxElement(p); p = p.parent)
          if (ts.isCallExpression(p) && /^(l|ln|lx|msg|lmsg|t|logger\.\w+|console\.\w+)$/.test(p.expression.getText())) marked = true;
          else if (ts.isBinaryExpression(p) && /^[!=]==?$/.test(p.operatorToken.getText())) marked = true;
        if (!marked) found.push(`${rel(file)}:${source.getLineAndCharacterOfPosition(node.getStart()).line + 1} ${text.trim().replace(/\s+/g, " ").slice(0, 100)}`);
      }
      ts.forEachChild(node, visit);
    };
    visit(source);
  }
  return found;
}

/** Textos usados fora do TypeScript: página do Modo Lite e botões da janela. */
const FIXED = ["Biblioteca", "Downloads", "Mostrar mais", "Interface completa", "Controles da janela", "Minimizar", "Maximizar", "Restaurar", "Fechar"];

module.exports = { root, markedTexts, serviceMessages, looseTexts, FIXED };
