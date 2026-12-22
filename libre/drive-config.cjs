// Arquivo de conexão do Google Drive (rclone.conf): troca a conta "pessoal" sem passar a chave pela
// linha de comando do Rclone, que qualquer programa do usuário consegue ver.
const fs = require("node:fs/promises");

/** Texto do rclone.conf sem a seção [pessoal]; as outras conexões ficam como estão. */
function withoutPersonal(text) {
  let inside = false;
  return text.replace(/^\uFEFF/, "").split(/\r?\n/).filter((line) => {
    const section = /^\s*\[(.+)\]\s*$/.exec(line);
    if (section) inside = section[1] === "pessoal";
    return !inside;
  }).join("\n").trimEnd();
}

/** Grava em "target" uma cópia de "source" com a [pessoal] nova, ainda sem autorização. */
async function prepare(source, target, clientId, clientSecret) {
  if (/[\r\n]/.test(clientId + clientSecret)) throw Error("A chave do Google tem uma quebra de linha.");
  let text = "";
  try { text = await fs.readFile(source, "utf8"); }
  catch (error) { if (error.code !== "ENOENT") throw error; }
  if (text.includes("RCLONE_ENCRYPT_V")) throw Error("O arquivo de conexão está protegido por senha do Rclone. Por segurança, ele não foi alterado.");
  const rest = withoutPersonal(text);
  const section = `[pessoal]\ntype = drive\nclient_id = ${clientId}\nclient_secret = ${clientSecret}\nscope = drive.file\n`;
  await fs.writeFile(target, (rest ? rest + "\n\n" : "") + section, { mode: 0o600 });
}

/** Apaga a cópia da conexão anterior deixada pelo assistente. Devolve true se havia uma. */
async function removeOldCopy(config) {
  try { await fs.unlink(config + ".antes-do-assistente"); return true; }
  catch (error) { if (error.code === "ENOENT") return false; throw error; }
}

module.exports = { prepare, removeOldCopy, withoutPersonal };
