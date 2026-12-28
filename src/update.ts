import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { version } from "../package.json";

interface Status { current: string; latest: string | null; canInstall: boolean }
const releases = "https://github.com/wuxutian2-bot/skill-dock/releases/latest";
let status: Status | null = null;
let checking = false;
let progress: number | null = null;
let error = "";
let notify: (text: string) => void;
let blocked: () => boolean;

export function updating() { return progress !== null; }

export function renderUpdate() {
  const target = status?.latest;
  const busy = progress !== null;
  const action = busy ? (progress === 100 ? "正在安装…" : "下载 " + progress + "%")
    : target ? (status?.canInstall ? "更新至 " : "查看 ") + "v" + target
    : checking ? "检查中…" : "检查更新";
  const detail = busy ? "验证通过后将安装并自动重启" :
    error || (checking ? "正在检查 GitHub Releases…" : target
      ? status?.canInstall ? "更新后将自动重启，保留设置和技能" : "未提供适用的签名包，可查看发布页"
      : status ? "已是最新版本" : "启动时自动检查 GitHub Releases");
  const pill = document.getElementById("pill-update");
  if (pill) {
    pill.hidden = !target;
    pill.textContent = busy ? action : "有新版";
    pill.title = busy ? detail : "点击展开，查看 v" + target;
  }
  const shortcut = document.querySelector<HTMLElement>(".pill-kbd");
  if (shortcut) shortcut.hidden = !!target;
  const info = document.getElementById("update-info");
  if (info) info.textContent = detail;
  const current = document.getElementById("update-current");
  if (current) current.textContent = "软件更新 · v" + (status?.current ?? version);
  for (const id of ["btn-update", "btn-settings-update"]) {
    const button = document.getElementById(id) as HTMLButtonElement | null;
    if (!button) continue;
    button.hidden = id === "btn-update" && !target;
    button.disabled = checking || busy;
    button.textContent = action;
    button.title = detail;
    button.onclick = () => {
      if (!target) void check();
      else if (status?.canInstall) void install(target);
      else void visitRelease();
    };
  }
  const link = document.getElementById("btn-release");
  if (link) link.onclick = () => void visitRelease();
  const retry = document.getElementById("btn-recheck");
  if (retry) {
    retry.hidden = !target || checking || busy;
    retry.onclick = () => void check();
  }
}

async function visitRelease() {
  try { await invoke("open_external_url", { url: releases }); }
  catch (e) { notify(String(e)); }
}

async function check() {
  if (checking || updating()) return;
  checking = true;
  error = "";
  renderUpdate();
  try { status = await invoke<Status>("check_update"); }
  catch (e) { error = String(e); }
  finally { checking = false; renderUpdate(); }
}

async function install(version: string) {
  if (checking || updating()) return;
  if (blocked()) { notify("请先完成当前技能操作"); return; }
  progress = 0;
  error = "";
  renderUpdate();
  try { await invoke("install_update", { version }); }
  catch (e) {
    progress = null;
    error = String(e);
    renderUpdate();
    notify(error);
  }
}

export function startUpdates(showToast: typeof notify, busy: typeof blocked) {
  notify = showToast;
  blocked = busy;
  void listen<number>("update:progress", event => {
    if (updating()) { progress = event.payload; renderUpdate(); }
  }).catch(() => {});
  void check();
}
