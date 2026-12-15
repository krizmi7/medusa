"use strict";
/** A Medusa (Tauri) — substitui "@electron-toolkit/utils" no processo principal. */
const electron = require("./electron-main.cjs");

const is = {
  get dev() {
    return !electron.app.isPackaged;
  },
};

const platform = {
  isWindows: process.platform === "win32",
  isMacOS: process.platform === "darwin",
  isLinux: process.platform === "linux",
};

const electronApp = {
  setAppUserModelId() {},
  setAutoLaunch: () => false,
  skipProxy: () => Promise.resolve(),
};

const optimizer = {
  watchWindowShortcuts() {},
  registerFramelessWindowIpc() {},
};

exports.is = is;
exports.platform = platform;
exports.electronApp = electronApp;
exports.optimizer = optimizer;
