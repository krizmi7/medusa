/** A Medusa — o que cada extensão de um instalador NSIS faz, refeito aqui. As de tela não fazem nada. */
import path from "node:path";
import { crc32 } from "node:zlib";
import { decodeAnsi, encodeAnsi, Unsupported } from "./nsis-run";
import type { Runner } from "./nsis-run";
import { applyVPatch } from "./vpatch";

/** Só mostram coisas: janelas, animações, sons e textos. */
const SCREEN =
  /^(?:nsdialogs|installoptions|animate|marquee|newadvsplash|advsplash|splash|nsisslideshow|animgif|delay|webctrl|nsweb|aero|nxs|nxstr|banner|buttonevent|buttonlinker|brandingurl|bgimage|skin\w*|notifyicon|tooltips|scrolllicense|linker|langdll|userinfo|findprocdll|killproc\w*|accesscontrol|uac|bass|wansis|dialogs|dialogsex|logex|taskbarprogress|w7tbp|realprogress|time)\.dll$/;

/** `args` vem na ordem em que a extensão lê: o último posto na pilha primeiro. */
type Plugin = (runner: Runner, args: string[]) => string[] | void;

const count = (data: Buffer, text: Buffer) => {
  let total = 0;
  for (let at = data.indexOf(text); at >= 0 && text.length; total++)
    at = data.indexOf(text, at + text.length);
  return total;
};

const unpackTo: Plugin = (runner, args) => {
  const [file, folder] = args.filter((arg) => !arg.startsWith("/"));
  const source = runner.contentOf(runner.absolute(file));
  if (!source) throw new Unsupported(`falta ${file}`);
  runner.putFolder(
    runner.options.unpack(source),
    folder ? runner.absolute(folder) : runner.output
  );
  return ["success"];
};

/** Só o que dá para refazer: descompactar com o unzip que vem no instalador. */
const command: Plugin = (runner, args) => {
  const line = args.find((arg) => !arg.startsWith("/")) ?? "";
  const words = [...line.matchAll(/"([^"]*)"|(\S+)/g)].map(
    ([, quoted, plain]) => quoted ?? plain
  );
  if (!/^unzip(?:\.exe)?$/i.test(path.win32.basename(words[0] ?? ""))) {
    runner.execute(line);
    return ["0", ""];
  }
  const [file, ...rest] = words.slice(1).filter((word) => !/^-/.test(word));
  if (!file || rest.length) throw new Unsupported(`programa ${line}`);
  const source = runner.contentOf(runner.absolute(file.replace(/"$/, "")));
  if (!source) throw new Unsupported(`falta ${file}`);
  const at = words.findIndex((word) => word === "-d");
  const password = words.find((word) => /^-P./.test(word))?.slice(2);
  runner.putFolder(
    runner.options.unpack(source, password),
    at > 0 ? runner.absolute(words[at + 1]) : runner.output
  );
  return ["0", ""];
};

const PLUGINS: Record<string, Plugin> = {
  "nsexec.dll::exec": command,
  "nsexec.dll::exectolog": command,
  "nsexec.dll::exectostack": command,
  "vpatch.dll::vpatchfile": (runner, [patch, from, to]) => {
    if (!runner.contentOf(from)) return ["An error occured while patching"];
    const result = applyVPatch(runner.read(patch), runner.read(from));
    if (result === "atual") return ["OK, new version already installed"];
    if (result === "outra") return ["No suitable patches were found"];
    runner.write(to, result);
    return ["OK"];
  },
  "crccheck.dll::gencrc": (runner, [file]) =>
    runner.contentOf(file) ? [String(crc32(runner.read(file)))] : ["0"],
  "textreplace.dll::_findinfile": (runner, [file, text]) =>
    runner.contentOf(file)
      ? [String(count(runner.read(file), encodeAnsi(text)))]
      : ["-1"],
  "textreplace.dll::_replaceinfile": (runner, args) => {
    const [from, to, text, other, options = ""] = args;
    if (/\/(?:PI|PO)=1/i.test(options)) throw new Unsupported("troca de texto");
    const target = to || from;
    const [before, after] = [encodeAnsi(text), encodeAnsi(other)];
    const data = runner.read(from);
    const total = count(data, before);
    if (total) {
      const parts = decodeAnsi(data).split(text);
      runner.write(target, encodeAnsi(parts.join(decodeAnsi(after))));
    }
    return [String(total)];
  },
  "nsisunz.dll::unzip": unpackTo,
  "nsisunz.dll::unziptolog": unpackTo,
  "nsisunz.dll::unziptostack": unpackTo,
  "nsis7z.dll::extract": unpackTo,
  "nsis7z.dll::extractwithdetails": unpackTo,
};

/** Partes do Windows que o instalador usa para desenhar a tela ou perguntar algo ao sistema. */
const HARMLESS =
  /^\s*(?:(?:user32|gdi32|shell32|comctl32|comdlg32|uxtheme|ole32|oleaut32|winmm|dwmapi|advapi32|msimg32|gdiplus)(?:\.dll)?::|\*)/i;
const KERNEL = /^\s*(?:kernel32(?:\.dll)?|kernel)::(\w+)/i;
const RISKY =
  /copy(?!mem)|move|delete|createfile|writefile|createprocess|winexec|loadlibrary|writeprivate|replacefile|shellexecute|shfileoperation/i;

/** Chamadas a funções de DLLs. As do GameVicio com PureLZMA fazem só a cópia de segurança dele. */
function systemCall(runner: Runner, args: string[]) {
  const call = args[0] ?? "";
  const kernel = KERNEL.exec(call)?.[1];
  const isBackup = /::PureLZMA_DLL_/i.test(call);
  if (
    !isBackup &&
    ((!HARMLESS.test(call) && !kernel) ||
      (!/^\s*\*/.test(call) && RISKY.test(call.split("(")[0])))
  )
    throw new Unsupported(`função ${call.slice(0, 120)}`);
  const answer = isBackup ? "1" : "0";
  for (const [, register, number, stack] of call.matchAll(
    /\.\s*(?:(r)(\d)|(s)\b)/gi
  )) {
    if (stack) runner.stack.push(answer);
    else
      runner.variables[Number(number) + (register === "R" ? 10 : 0)] = answer;
  }
}

/** `given` e `taken`: valores postos na pilha logo antes da chamada e tirados logo depois. */
export function runPlugin(
  runner: Runner,
  file: string,
  action: string,
  given: number,
  taken: number
) {
  const { stack } = runner;
  const args = given ? stack.splice(-given).reverse() : [];
  if (file === "system.dll") {
    if (action === "call") return systemCall(runner, args);
    if (action === "alloc") stack.push("1");
    return;
  }
  const plugin = PLUGINS[`${file}::${action}`];
  if (plugin) {
    const answers = plugin(runner, args) ?? [];
    // A primeira resposta é a de cima da pilha.
    stack.push(...answers.slice(0, taken).reverse());
    return;
  }
  if (SCREEN.test(file) || action === "_unload") {
    for (let i = 0; i < taken; i++) stack.push("0");
    return;
  }
  throw new Unsupported(
    `extensão ${path.basename(file)}::${action} ${args.join(" | ").slice(0, 160)}`
  );
}
