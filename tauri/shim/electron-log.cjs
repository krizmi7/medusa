"use strict";
/**
 * A Medusa (Tauri) — substitui "electron-log" no processo principal.
 *
 * Implementa só o que src/main/services/logger.ts usa: escopos, níveis, arquivo escolhido por
 * transports.file.resolvePathFn, console e captura de erros. Grava no mesmo formato de linha do
 * electron-log ("[data hora] [nível] (escopo) mensagem"), nos mesmos arquivos de antes.
 */
const fs = require("node:fs");
const path = require("node:path");
const util = require("node:util");

const LEVELS = ["error", "warn", "info", "verbose", "debug", "silly"];
const MAX_SIZE = 1024 * 1024; // como o electron-log: 1 MB por arquivo, depois vira .old

function pad(value, size = 2) {
  return String(value).padStart(size, "0");
}

function stamp(date) {
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())} ${pad(date.getHours())}:${pad(date.getMinutes())}:${pad(date.getSeconds())}.${pad(date.getMilliseconds(), 3)}`;
}

function format(data) {
  return data
    .map((item) => {
      if (typeof item === "string") return item;
      if (item instanceof Error) return item.stack || item.message;
      return util.inspect(item, { depth: 5, breakLength: Infinity });
    })
    .join(" ");
}

const checkedFiles = new Set();
function rotate(file) {
  if (checkedFiles.has(file)) return;
  checkedFiles.add(file);
  try {
    if (fs.statSync(file).size > MAX_SIZE) fs.renameSync(file, file.replace(/(\.[^.]*)?$/, ".old$1"));
  } catch {
    /* arquivo ainda não existe */
  }
}

const transports = {
  file: {
    level: "silly",
    resolvePathFn: null,
    maxSize: MAX_SIZE,
    getFile() {
      return { path: "" };
    },
  },
  console: {
    level: "silly",
    format: "",
  },
  ipc: { level: false },
  remote: { level: false },
};

function allowed(transportLevel, level) {
  if (transportLevel === false) return false;
  const limit = LEVELS.indexOf(transportLevel || "silly");
  return LEVELS.indexOf(level) <= (limit < 0 ? LEVELS.length : limit);
}

function write(level, scope, data) {
  const date = new Date();
  const message = { date, level, scope, data, variables: {} };
  const text = `[${stamp(date)}] [${level}]${scope ? ` (${scope})` : ""} ${format(data)}`;
  if (allowed(transports.console.level, level)) {
    (level === "error" ? console.error : level === "warn" ? console.warn : console.log)(text);
  }
  if (allowed(transports.file.level, level) && typeof transports.file.resolvePathFn === "function") {
    try {
      const file = transports.file.resolvePathFn({}, message);
      if (file) {
        fs.mkdirSync(path.dirname(file), { recursive: true });
        rotate(file);
        fs.appendFileSync(file, text + "\n");
      }
    } catch {
      /* sem disco: segue só no console */
    }
  }
}

function makeLogger(scope) {
  const logger = {};
  for (const level of LEVELS) logger[level] = (...data) => write(level, scope, data);
  logger.log = (...data) => write("info", scope, data);
  return logger;
}

const log = makeLogger(null);
log.transports = transports;
log.levels = LEVELS.slice();
log.scope = (name) => makeLogger(name);
log.initialize = () => undefined;
log.create = () => log;
log.hooks = [];
log.variables = {};
log.functions = log;
log.catchErrors = () => log;
log.errorHandler = {
  started: false,
  startCatching() {
    if (this.started) return;
    this.started = true;
    process.on("uncaughtException", (error) => write("error", null, ["Uncaught Exception:", error]));
    process.on("unhandledRejection", (reason) => write("error", null, ["Unhandled Rejection:", reason]));
  },
  stopCatching() {},
};
log.eventLogger = { startLogging() {}, stopLogging() {} };

module.exports = log;
module.exports.default = log;
