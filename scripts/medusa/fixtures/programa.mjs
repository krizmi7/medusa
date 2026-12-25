// Medusa — programas do Windows de mentira para os testes, com o que o identificador olha: bits, textos e assinatura.
import { createHash } from "node:crypto";

/** `signer`: "valve" = assinatura que bate com o arquivo; "copiada" = a da Valve colada em outro arquivo. */
export function program(bits, text = "", signer = "") {
  const start = Buffer.alloc(512);
  start.write("MZ");
  start.writeUInt32LE(0x80, 0x3c);
  start.write("PE\0\0", 0x80, "latin1");
  start.writeUInt16LE(bits === 64 ? 0x8664 : 0x14c, 0x84);
  const body = Buffer.from(`${text}\0`, "latin1");
  if (!signer) return Buffer.concat([start, body]);
  const checksum = 0x80 + 24 + 64;
  const entry = 0x80 + 24 + (bits === 64 ? 112 : 96) + 32;
  const name = Buffer.from("Valve Corp.");
  start.writeUInt32LE(start.length + body.length, entry);
  start.writeUInt32LE(name.length + 32, entry + 4);
  const hash = createHash("sha256").update(start.subarray(0, checksum)).update(start.subarray(checksum + 4, entry)).update(start.subarray(entry + 8)).update(body);
  return Buffer.concat([start, body, name, signer === "valve" ? hash.digest() : Buffer.alloc(32, 1)]);
}

const STEAM_API = "SteamInternal_CreateInterface";
/** O conteúdo de cada tipo de arquivo citado em jogos.json. */
export const KINDS = {
  "valve-32": () => program(32, STEAM_API, "valve"),
  "valve-64": () => program(64, STEAM_API, "valve"),
  "codex-64": () => program(64, STEAM_API, "copiada"),
  "goldberg-32": () => program(32, "steam_settings"),
  "goldberg-64": () => program(64, "steam_settings"),
  "galaxy-64": () => program(64, "GOG Galaxy Library GalaxyPeer"),
  "programa-32": () => program(32),
  "programa-64": () => program(64),
  "chama-steam-32": () => program(32, "SteamUserStats"),
  "chama-steam-64": () => program(64, "SteamUserStats"),
  "chama-galaxy": () => program(64, "Galaxy.Api GalaxyPeer"),
  "chama-as-duas": () => program(64, "SteamUserStats Galaxy.Api"),
};
