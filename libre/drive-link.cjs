// Recados entre a Medusa e o Assistente do Google Drive (programa separado), na pasta "libre" dos dados.
// Nenhum deles tem chave, token ou e-mail.
//   drive-estado.json  a Medusa escreve: a opção "Salvar no meu Google Drive" está ligada?
//   drive-ligar.json   o assistente escreve depois de conectar; a Medusa liga a opção ao abrir e o apaga.
// O assistente usa a existência deste arquivo para saber que esta Medusa entende o recado.
const fs = require("node:fs/promises");
const path = require("node:path");

const STATUS = "drive-estado.json";
const REQUEST = "drive-ligar.json";

const readJson = async (file) => {
  try {
    return JSON.parse((await fs.readFile(file, "utf8")).replace(/^﻿/, ""));
  } catch {
    return null;
  }
};

/** O assistente pediu para ligar o Drive? */
async function pendingRequest(dir) {
  return (await readJson(path.join(dir, REQUEST)))?.ligar === true;
}

async function clearRequest(dir) {
  await fs.rm(path.join(dir, REQUEST), { force: true });
}

/** Grava só quando muda, sem deixar o arquivo pela metade. */
async function writeStatus(dir, enabled) {
  const file = path.join(dir, STATUS);
  if ((await readJson(file))?.ligado === enabled) return false;
  await fs.mkdir(dir, { recursive: true });
  const temp = file + ".tmp";
  await fs.writeFile(temp, JSON.stringify({ versao: 1, ligado: enabled, atualizadoEm: new Date().toISOString() }));
  await fs.rename(temp, file);
  return true;
}

module.exports = { pendingRequest, clearRequest, writeStatus };
