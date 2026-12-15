// Medusa — testes do XP e do nível (libre/progression.cjs). Sem dependências: node scripts/medusa/test-progression.cjs
"use strict";
const assert = require("node:assert/strict");
const path = require("node:path");
const rules = require(path.join(__dirname, "..", "..", "libre", "progression.cjs"));

let passed = 0;
const test = (name, fn) => {
  fn();
  passed++;
  console.log(`ok - ${name}`);
};

test("total = XP acumulado até o nível + XP dentro do nível (0 a 200 mil)", () => {
  for (let total = 0; total <= 200_000; total += 137) {
    const info = rules.levelInfo(total);
    let start = 0;
    for (let level = 1; level < info.level; level++) start += rules.xpToNext(level);
    assert.equal(start + info.xpInLevel, total);
    assert.ok(info.xpInLevel < info.xpForNext);
    assert.equal(info.xpForNext, rules.xpToNext(info.level));
  }
});

test("perfil e barra usam o mesmo XP total (948 → nível 4, 948 / 1.022, faltam 74)", () => {
  const info = rules.levelInfo(948);
  assert.equal(info.level, 4);
  assert.equal(info.levelStart, 573);
  assert.equal(info.nextLevelAt, 1022);
  assert.equal(info.levelStart + info.xpInLevel, info.total);
  for (let total = 0; total < 50_000; total += 97) {
    const i = rules.levelInfo(total);
    assert.ok(i.levelStart <= total && total < i.nextLevelAt);
    assert.equal(rules.levelInfo(i.nextLevelAt).level, i.level + 1);
  }
});

test("mesma conquista do mesmo jogo em chaves diferentes conta uma vez (caso real do Doki Doki)", () => {
  const ledger = rules.emptyLedger();
  ledger.games = {
    "custom:415a7ecf": "Doki Doki Literature Club Plus",
    "custom:7cd50e42": "Doki Doki Literature Club Plus",
    "steam:1388880": "Doki Doki Literature Club Plus!",
  };
  for (const [g, t] of [["custom:415a7ecf", 1], ["custom:7cd50e42", 2], ["steam:1388880", 3]]) {
    ledger.awards[rules.awardKey(g, "dont_quit")] = { x: 13, r: "comum", p: 60, t, g };
  }
  const summary = rules.summarize(ledger);
  assert.equal(summary.total, 13);
  assert.equal(summary.achievements, 1);
  assert.equal(summary.duplicatesIgnored, 2);
});

test("jogo adicionado de novo não ganha o XP outra vez", () => {
  const ledger = rules.emptyLedger();
  const schema = [{ name: "A", percent: 40 }, { name: "B", percent: 5 }];
  const first = rules.evaluateGame(ledger, "custom:1", "Black Souls", schema, [{ name: "A", unlockTime: 1 }], 10);
  assert.equal(first.awards.length, 1);
  const again = rules.evaluateGame(ledger, "custom:2", "BLACK SOULS", schema, [{ name: "A", unlockTime: 1 }, { name: "B", unlockTime: 2 }], 20);
  assert.deepEqual(again.awards.map((a) => a.name), ["B"]);
  const summary = rules.summarize(ledger);
  assert.equal(summary.total, rules.xpForPercent(40) + rules.xpForPercent(5) + (summary.platinumXp ?? 0));
});

test("platina não repete entre chaves do mesmo jogo", () => {
  const ledger = rules.emptyLedger();
  const schema = [{ name: "A", percent: 40 }];
  const a = rules.evaluateGame(ledger, "custom:1", "Jogo X", schema, [{ name: "A" }], 1);
  const b = rules.evaluateGame(ledger, "custom:2", "Jogo X", schema, [{ name: "A" }], 2);
  assert.ok(a.platinum);
  assert.equal(b.platinum, null);
  assert.equal(rules.summarize(ledger).platinums, 1);
});

test("XP mostrado de conquista bloqueada é o mesmo que ela rende ao desbloquear", () => {
  const schemas = [
    [{ name: "A", percent: 12 }, { name: "B" }, { name: "C", percent: 70 }],
    [{ name: "A" }, { name: "B" }],
  ];
  for (const schema of schemas) {
    for (const item of schema) {
      const ledger = rules.emptyLedger();
      const projected = rules.projectedXp(schema, item.name);
      const result = rules.evaluateGame(ledger, "custom:z", "Z", schema, [{ name: item.name }], 1);
      assert.equal(result.awards[0].xp, projected.xp, `${item.name}`);
    }
  }
  assert.deepEqual(rules.projectedXp([{ name: "A" }], "A"), { xp: rules.NEUTRAL_XP, estimated: true });
});

test("títulos em outros alfabetos não se confundem (só o número em comum)", () => {
  const ledger = rules.emptyLedger();
  const schema = [{ name: "ACH_1", percent: 50 }];
  const unlocked = [{ name: "ACH_1", unlockTime: 1 }];
  const first = rules.evaluateGame(ledger, "custom:a", "Готика 2", schema, unlocked);
  const second = rules.evaluateGame(ledger, "custom:b", "Сталкер 2", schema, unlocked);
  assert.equal(first.awards.length, 1);
  assert.equal(second.awards.length, 1);
  assert.ok(first.platinum && second.platinum);
  // O mesmo jogo com outra chave continua contando uma vez só.
  assert.equal(rules.evaluateGame(ledger, "custom:c", "ГОТИКА 2", schema, unlocked).awards.length, 0);
});

test("total do resumo = XP das conquistas + XP das platinas", () => {
  const ledger = rules.emptyLedger();
  const schema = [{ name: "A", percent: 2 }, { name: "B", percent: 30 }];
  rules.evaluateGame(ledger, "steam:9", "Nove", schema, [{ name: "A" }, { name: "B" }], 1);
  const s = rules.summarize(ledger);
  assert.equal(s.total, s.achievementXp + s.platinumXp);
  assert.ok(s.platinumXp > 0);
});

console.log(`\n${passed} testes passaram`);
