/**
 * Medusa — conquistas LOCAIS do BLACK SOULS (RPG Maker VX Ace) a partir dos saves do jogo.
 *
 * A versão analisada (Remastered 0.6.7h PT-BR, sem Steam) não tem sistema de conquistas: nenhum
 * script do jogo cita conquistas ou a Steam. As conquistas da versão Steam (AppID 3755860) são,
 * quase todas, "derrote o chefe X" ou "veja o final Y".
 *
 * Regra de prova (nada é marcado por suposição): uma conquista de chefe só é detectável se existir
 * um interruptor — global ($game_switches) ou local do evento ($game_self_switches) — que o jogo
 * LIGA SOMENTE no ramo de vitória da batalha contra aquele chefe. Isso é verificado nos próprios
 * dados instalados (Troops, Map*.rvdata2, CommonEvents) toda vez que a configuração é feita; se
 * outro comando também liga o interruptor (cena, final, outro chefe), a conquista fica de fora.
 *
 * Os finais NÃO são detectáveis: os interruptores de final são ligados na cena final e desligados
 * de novo (mapa ED) antes de qualquer save — o save nunca guarda o final visto.
 *
 * Arquivo sem dependências do Electron: testado por scripts/medusa/test-black-souls.mjs (via esbuild).
 */
import fs from "node:fs";
import path from "node:path";
import { readMarshal, readMarshalSequence, RubyHash, symbolKey, type RubyObject } from "./ruby-marshal";

export const BLACK_SOULS_STEAM_APPID = "3755860";
export const BLACK_SOULS_SAVE_SLOTS = 16; // DataManager.savefile_max do jogo

/**
 * Conquista (nome da API da Steam) → grupos de inimigos (Troops) que são aquele chefe.
 * O nome esperado de cada grupo é conferido nos dados instalados: se não bater, a versão é outra.
 */
export const BOSS_TROOPS: Record<string, [number, string][]> = {
  HIENA: [[137, "Hyena of Hunger"]],
  HENZERU: [[136, "ヘンゼル, グレーテル"], [310, "ヘンゼル, グレーテル犯す"]],
  HAMERUN: [[140, "ハーメルンの笛吹き男, 疫病ネズミ*4"]],
  HADAKA: [[139, "Rei de Ferro"]],
  YROIKISHI: [[142, "鎧を履いた騎士, 弓兵*6"]],
  ADAMU: [[150, "野獣アダム, 美女ラ・ベル"]],
  TAIYOUNOKISHI: [[163, "太陽の騎士, 北風の騎士"]],
  SHINDERERA: [[161, "Ash-clad Princess Cinderella"], [235, "Ash-clad Princess Cinderella"], [315, "灰かぶり姫シンデレラ2回目"]],
  KURAKEN: [[220, "Trashlord Kraken"]],
  RIRITH: [[289, "Divine Mistake Lilith"]],
  BEHIMOS: [[138, "Monster Behemoth"], [162, "怪獣ベヒモス2回目"]],
  PATORASH: [[152, "Devourer Patrasche"]],
  KANSHISHA: [[180, "One Who Observes"]],
  BAFO: [[257, "Black Judge Baphomet"]],
  KOKURYU: [[255, "Black Drake Caramille"]],
  KAERU: [[156, "Princess Frog"]],
  NINGYO: [[159, "Little Mermaid"]],
  HANCE: [[149, "Iron Hans"]],
  SHIRAYUKI: [[158, "白雪姫, 小人*7"]],
  RAPUN: [[157, "Rapunzel"]],
  MAKINOBASHA: [[160, "Pumpkin Carriage"]],
  KUROKISHI: [[190, "Black Vanguard Lindamea"], [229, "黒の尖兵リンダメア2回目"]],
  VIRUTO: [[260, "Demonbeast Vilt"]],
  BUMEREN: [[141, "ブレーメンの音楽隊"]],
  BANDA: [[176, "Bandersnatch"]],
  UTAUHONE: [[153, "Singing Bone"]],
  JABA: [[307, "Jabberwock"]],
  AKAZUKIN: [[231, "紅ずきん, ポロ"], [232, "紅ずきん死を悟る"]],
  SHIRASU: [[304, "Beloved White Dragon Shirasu"]],
  VICTORIA: [[228, "Demon of Desire Victoria"]],
  HELKAISER: [[155, "Undead Drake Helkaiser"]],
  SHIKIJOU: [[314, "Demônio da Luxúria Satry"]],
  AHIRU: [[143, "Ugly Duckling"]],
  GOUMONJOOU: [[164, "Torture Queen Elisabeth Bathory"]],
  MAMENOKI: [[144, "The Beanstalk Jack"]],
  NOROWASHIANI: [[317, "Irmão Amaldiçoado João"]],
  NOROWASHIIMO: [[318, "Irmã Amaldiçoada Maria"]],
  MATCHIURI: [[151, "Little Match Girl"]],
  GOOSE: [[226, "Golden Goose"]],
  ARAJIN: [[147, "Mage Aladdin"]],
  PETERNPAN: [[145, "Petern Pan"]],
  SEIJOKATARINA: [[197, "Saint Catherine"]],
  TOKEIWANI: [[259, "Clock Crok"]],
  SHINDOBATO: [[146, "King Sinbad"]],
  FURYU: [[154, "Rotting Drake Helkaiser"]],
  SEIJUJANNU: [[227, "Holy Beast Jeanne d'Arc"]],
  HIRYUHERU: [[134, "Drake Helkaiser"], [135, "飛竜ヘルカイザー2回目"]],
  VAMPARE: [[309, "Vampire"]],
  ROBANOOU: [[148, "Donkey King"]],
  DEMON: [[263, "Nameless Demon"]],
};

/** Conquistas que o save não consegue comprovar nesta versão, e por quê. */
export const ENDINGS = [
  "A_END", "B_END", "C_END", "D_END", "DOROSH_END", "LEAF_END", "ERUMA_END", "GESU_END",
  "JANU_END", "KATARINA_END", "REDHOOD_END", "MIRANDA_END", "ERIZABEDO_END", "VIKUTORIA_END",
];
export const ENDING_REASON = "O jogo não guarda no save qual final você viu.";
export const SHARED_REASON = "O jogo marca esse chefe como derrotado também em outras cenas, então o save não prova que foi você.";
export const NO_MARK_REASON = "O jogo não guarda no save a vitória contra esse chefe.";
export const UNKNOWN_BOSS: Record<string, string> = {
  ITENDEDTHESTORY: "Não dá para identificar esse chefe com segurança nos arquivos do jogo.",
};

/**
 * Prova de vitória: um interruptor que só o ramo de vitória da batalha liga.
 * `unless`: o mesmo interruptor também é ligado por outra cena, mas só numa página de evento que
 * exige outro interruptor ligado (e esse nunca é desligado pelo jogo). Se, em cada grupo, algum
 * desses interruptores está DESLIGADO no save, aquela cena nunca rodou — então foi a vitória.
 */
export type Evidence = { switch: number; unless?: number[][] } | { self: [number, number, string] };

export interface BlackSoulsAnalysis {
  /** A pasta tem um jogo do RPG Maker VX Ace (RGSS3) com dados não criptografados. */
  engine: boolean;
  /** Nomes dos grupos de inimigos conferem com a versão analisada. */
  versionMatches: boolean;
  mismatches: string[];
  /** Conquista → interruptores que provam a vitória (basta um ligado). */
  evidence: Record<string, Evidence[]>;
  /** Conquista → motivo de não ser detectável (texto simples, para a interface). */
  excluded: Record<string, string>;
  /** Conquista → detalhe técnico do motivo (para o registro e os testes). */
  details: Record<string, string>;
  /** Arquivos de dados lidos (com data/tamanho) — se mudarem, a configuração é refeita. */
  fingerprint: string;
  dataFiles: number;
  problems: string[];
}

export type Command = { code: number; indent: number; parameters: unknown[] };

const readData = (dir: string, name: string) => readMarshal(fs.readFileSync(path.join(dir, name)));

export type CommandList = { map: number; event: number; list: Command[]; guards: number[] | null };

/** Interruptores exigidos pela condição da página do evento (switch1/switch2). */
function pageGuards(page: RubyObject): number[] {
  const condition = page.condition as RubyObject | undefined;
  if (!condition) return [];
  const guards: number[] = [];
  if (condition.switch1_valid === true) guards.push(Number(condition.switch1_id));
  if (condition.switch2_valid === true) guards.push(Number(condition.switch2_id));
  return guards.filter((id) => id > 0);
}

function commandLists(dataDir: string) {
  const lists: CommandList[] = [];
  const files = fs.readdirSync(dataDir).filter((name) => /^Map\d{3}\.rvdata2$/i.test(name)).sort();
  for (const name of files) {
    const map = Number(/\d+/.exec(name)![0]);
    const data = readData(dataDir, name) as RubyObject;
    const events = data.events instanceof RubyHash ? data.events.entries : [];
    for (const [id, event] of events) {
      for (const page of ((event as RubyObject).pages as RubyObject[]) ?? []) {
        lists.push({ map, event: Number(id), list: (page.list as Command[]) ?? [], guards: pageGuards(page) });
      }
    }
  }
  const common = readData(dataDir, "CommonEvents.rvdata2") as (RubyObject | null)[];
  // Eventos comuns e de batalha podem ser chamados de vários lugares: sem condição de página utilizável.
  for (const event of common) if (event) lists.push({ map: 0, event: Number(event.id), list: (event.list as Command[]) ?? [], guards: null });
  const troops = readData(dataDir, "Troops.rvdata2") as (RubyObject | null)[];
  for (const troop of troops) {
    if (!troop) continue;
    for (const page of (troop.pages as RubyObject[]) ?? []) lists.push({ map: -1, event: Number(troop.id), list: (page.list as Command[]) ?? [], guards: null });
  }
  return { lists, files: [...files, "CommonEvents.rvdata2", "Troops.rvdata2"], troops };
}

const evidenceKey = (evidence: Evidence) =>
  "switch" in evidence ? `sw:${evidence.switch}` : `self:${evidence.self.join(":")}`;

/**
 * Para cada interruptor ligado em algum evento: de quais vitórias ele é ligado (id do grupo de
 * inimigos) ou `null` quando é ligado fora do ramo de vitória de uma batalha.
 */
interface Setter {
  /** Grupo de inimigos vencido logo antes (ou null: ligado fora de um ramo de vitória). */
  win: number | null;
  /** Interruptores que a página exige ligados (null = evento comum/batalha, sem condição usável). */
  guards: number[] | null;
}

function collectSetters(lists: CommandList[]) {
  const setters = new Map<string, { evidence: Evidence; wins: (number | null)[]; all: Setter[] }>();
  /** Interruptor → listas de comandos que o DESLIGAM (ex.: o reinício do Novo Jogo+). */
  const turnedOff = new Map<number, Set<number>>();
  let massReset = false;
  const add = (evidence: Evidence, win: number | null, guards: number[] | null) => {
    const key = evidenceKey(evidence);
    const entry = setters.get(key) ?? { evidence, wins: [], all: [] };
    entry.wins.push(win);
    entry.all.push({ win, guards });
    setters.set(key, entry);
  };
  for (const [listIndex, { map, event, list, guards }] of lists.entries()) {
    let battle: number | null = null;
    let battleIndent = 0;
    let branch: "win" | "pending" | "other" = "other";
    for (const command of list) {
      const code = Number(command.code);
      const indent = Number(command.indent);
      const p = command.parameters ?? [];
      if (battle !== null && indent < battleIndent) battle = null;
      if (code === 301) {
        // Processar batalha: [tipo, id do grupo, pode fugir, pode perder]
        battle = p[0] === 0 ? Number(p[1]) : null;
        battleIndent = indent;
        // Sem ramos (não pode fugir nem perder): perder é fim de jogo, o que vem depois é vitória.
        branch = p[2] || p[3] ? "pending" : "win";
        continue;
      }
      if (battle !== null && indent === battleIndent) {
        if (code === 601) branch = "win"; // Se vencer
        else if (code === 602 || code === 603) branch = "other"; // Se fugir / Se perder
        else if (code === 604) branch = "win"; // fim dos ramos: só chega aqui quem não perdeu
      }
      const win = battle !== null && branch === "win" && indent >= battleIndent ? battle : null;
      if (code === 121 && p[2] === 0) {
        for (let id = Number(p[0]); id <= Number(p[1]); id++) add({ switch: id }, win, guards);
      } else if (code === 121) {
        for (let id = Number(p[0]); id <= Number(p[1]); id++) {
          const where = turnedOff.get(id) ?? new Set<number>();
          where.add(listIndex);
          turnedOff.set(id, where);
        }
      } else if (code === 123 && p[1] === 0 && map > 0) {
        add({ self: [map, event, String(p[0])] }, win, guards);
      } else if ((code === 355 || code === 655) && /self_switches|adv_switches/.test(String(p[0]))) {
        const script = String(p[0]).trim();
        // Script que liga interruptores em massa: não dá para saber quais; anula tudo que for global.
        if (!/false\s*\)\s*$/.test(script)) add({ switch: -1 }, null, null);
        // Que desliga interruptores globais em massa: nenhum serve de trava.
        else if (/adv_switches/.test(script)) massReset = true;
      }
    }
  }
  return { setters, turnedOff, massReset };
}

/**
 * Núcleo da prova de vitória (vale para qualquer jogo do RPG Maker): para cada conquista, os grupos de
 * inimigos que são aquele chefe → interruptores que SÓ a vitória contra eles liga (ver Evidence).
 */
export function winEvidence(lists: CommandList[], mapping: Record<string, number[]>, troopName: Map<number, string>) {
  const result = { evidence: {} as Record<string, Evidence[]>, excluded: {} as Record<string, string>, details: {} as Record<string, string> };
  const { setters, turnedOff, massReset } = collectSetters(lists);
  const massScript = setters.has("sw:-1");
  /**
   * Trava confiável para a prova X: o interruptor G só é desligado junto com o próprio X (ex.: o
   * Novo Jogo+ zera os dois). Assim, "X ligado e G desligado" garante que a cena que exige G não
   * rodou desde a última vez que X foi zerado.
   */
  const lockable = (guard: number, proof: number) =>
    !massReset && [...(turnedOff.get(guard) ?? [])].every((list) => turnedOff.get(proof)?.has(list));
  for (const [api, troopIds] of Object.entries(mapping)) {
    const ids = new Set(troopIds);
    const proofs: Evidence[] = [];
    const conflicts: string[] = [];
    for (const { evidence, wins, all } of setters.values()) {
      if ("switch" in evidence && evidence.switch < 0) continue;
      if (!wins.some((win) => win !== null && ids.has(win))) continue;
      const exclusive = wins.every((win) => win !== null && ids.has(win));
      if (exclusive && !("switch" in evidence && massScript)) {
        proofs.push(evidence);
        continue;
      }
      // Outras cenas também ligam o interruptor: ainda serve se TODAS elas estão em páginas que
      // exigem um interruptor que o jogo nunca desliga — o save mostra se aquela cena rodou.
      const others = all.filter((setter) => !(setter.win !== null && ids.has(setter.win)));
      const proofId = "switch" in evidence ? evidence.switch : -1;
      const blockers = others.map((setter) => (setter.guards ?? []).filter((guard) => lockable(guard, proofId)));
      if ("switch" in evidence && !massScript && blockers.every((group) => group.length > 0)) {
        const unique = [...new Map(blockers.map((group) => [group.join(","), group])).values()];
        proofs.push({ switch: evidence.switch, unless: unique });
        continue;
      }
      {
        const others = [...new Set(wins.map((win) => (win === null ? "fora de batalha" : (troopName.get(win) ?? String(win)))))];
        conflicts.push(`${evidenceKey(evidence)} também é ligado por: ${others.filter((name) => ![...ids].some((id) => troopName.get(id) === name)).join(", ")}`);
      }
    }
    if (proofs.length) result.evidence[api] = proofs;
    else {
      result.excluded[api] = conflicts.length ? SHARED_REASON : NO_MARK_REASON;
      result.details[api] = conflicts.length ? conflicts.join("; ") : "nenhum interruptor ligado no ramo de vitória";
    }
  }
  return result;
}

export function isRgss3Game(gameDir: string) {
  const ini = (() => {
    try {
      return fs.readFileSync(path.join(gameDir, "Game.ini"), "latin1");
    } catch {
      return "";
    }
  })();
  return (
    /RGSS30\d\.dll/i.test(ini) &&
    /Scripts\.rvdata2/i.test(ini) &&
    fs.existsSync(path.join(gameDir, "Data", "Troops.rvdata2")) &&
    fs.existsSync(path.join(gameDir, "Data", "CommonEvents.rvdata2"))
  );
}

/** Data/tamanho dos arquivos de dados: muda se o jogo for atualizado ou trocado. */
export function dataFingerprint(gameDir: string) {
  const dataDir = path.join(gameDir, "Data");
  try {
    return fs
      .readdirSync(dataDir)
      .filter((name) => /\.rvdata2$/i.test(name))
      .sort()
      .map((name) => {
        const stat = fs.statSync(path.join(dataDir, name));
        return `${name}:${stat.size}:${Math.round(stat.mtimeMs)}`;
      })
      .join("|");
  } catch {
    return "";
  }
}

export function analyzeBlackSouls(gameDir: string): BlackSoulsAnalysis {
  const result: BlackSoulsAnalysis = {
    engine: isRgss3Game(gameDir),
    versionMatches: false,
    mismatches: [],
    evidence: {},
    excluded: {},
    details: {},
    fingerprint: dataFingerprint(gameDir),
    dataFiles: 0,
    problems: [],
  };
  if (!result.engine) {
    result.problems.push("Não encontrei os arquivos do jogo na pasta dele.");
    return result;
  }
  if (fs.existsSync(path.join(gameDir, "Game.rgss3a"))) {
    result.problems.push("Os arquivos desta versão do jogo são criptografados, então o Medusa não consegue ler.");
    return result;
  }
  const dataDir = path.join(gameDir, "Data");
  let collected: ReturnType<typeof commandLists>;
  try {
    collected = commandLists(dataDir);
  } catch (error) {
    result.problems.push(`Não foi possível ler os dados do jogo: ${error instanceof Error ? error.message : String(error)}`);
    return result;
  }
  result.dataFiles = collected.files.length;
  const troopName = new Map<number, string>();
  for (const troop of collected.troops) if (troop) troopName.set(Number(troop.id), String(troop.name ?? ""));
  for (const [api, troops] of Object.entries(BOSS_TROOPS)) {
    for (const [id, name] of troops) {
      if (troopName.get(id) !== name) result.mismatches.push(`${api}: grupo ${id} é "${troopName.get(id) ?? "—"}", esperado "${name}"`);
    }
  }
  result.versionMatches = result.mismatches.length === 0;
  if (!result.versionMatches) {
    result.problems.push("Esta versão do jogo é diferente da que o Medusa conhece, então nada foi ativado.");
    return result;
  }

  const found = winEvidence(collected.lists, Object.fromEntries(Object.entries(BOSS_TROOPS).map(([api, troops]) => [api, troops.map(([id]) => id)])), troopName);
  Object.assign(result.evidence, found.evidence);
  Object.assign(result.excluded, found.excluded);
  Object.assign(result.details, found.details);
  for (const api of ENDINGS) result.excluded[api] = ENDING_REASON;
  Object.assign(result.excluded, UNKNOWN_BOSS);
  return result;
}

export const saveSlots = (gameDir: string) =>
  Array.from({ length: BLACK_SOULS_SAVE_SLOTS }, (_, i) => path.join(gameDir, `Save${String(i + 1).padStart(2, "0")}.rvdata2`));

export interface SaveState {
  switches: unknown[];
  selfSwitches: RubyHash;
  frames: number | null;
}

/** Lê os interruptores de um save do VX Ace (cabeçalho + conteúdo). Lança erro se estiver incompleto. */
export function readSaveState(data: Uint8Array): SaveState {
  const [, contents] = readMarshalSequence(data, 2);
  const switches = (symbolKey(contents, "switches") as RubyObject | undefined)?.data;
  const selfSwitches = (symbolKey(contents, "self_switches") as RubyObject | undefined)?.data;
  if (!Array.isArray(switches) || !(selfSwitches instanceof RubyHash)) throw new Error("save sem interruptores");
  const system = symbolKey(contents, "system") as RubyObject | undefined;
  const frames = typeof system?.frames_on_save === "number" ? system.frames_on_save : null;
  return { switches, selfSwitches, frames };
}

export function provenAchievements(state: SaveState, evidence: Record<string, Evidence[]>) {
  const proven: string[] = [];
  for (const [api, proofs] of Object.entries(evidence)) {
    const ok = proofs.some((proof) => {
      if (!("switch" in proof)) return state.selfSwitches.get(proof.self) === true;
      if (state.switches[proof.switch] !== true) return false;
      // Cada cena alternativa exige algum interruptor que está desligado → nenhuma rodou.
      return (proof.unless ?? []).every((group) => group.some((id) => state.switches[id] !== true));
    });
    if (ok) proven.push(api);
  }
  return proven;
}
