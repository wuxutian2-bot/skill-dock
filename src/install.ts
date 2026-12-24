import { invoke } from "@tauri-apps/api/core";
import { icon } from "./icons";
import type { SkillEntry, SkillInstall, ScanReport } from "./types";

interface Target {
  key: string;
  label: string;
  path: string;
  newRoot: boolean;
  blocked: string | null;
}
interface Options { targets: Target[]; warnings: string[]; linkBlocked: boolean }
interface Outcome { installed: string[]; failed: string[]; report: ScanReport }

let dialog: HTMLDialogElement | null = null;
let busy = false;

export const installing = () => busy;
export const installDialogActive = () => !!dialog;

export function dismissInstallDialog() {
  if (!dialog) return;
  dialog.close();
  dialog.remove();
  dialog = null;
}

export function openInstallDialog(
  skill: SkillEntry,
  first: SkillInstall,
  escape: (value: string) => string,
  onReport: (report: ScanReport) => void,
) {
  if (dialog || busy) return;
  const box = document.createElement("dialog");
  dialog = box;
  box.className = "modal-card install-dialog";
  box.setAttribute("aria-label", "安装到其他 Agent");
  const labels = new Map<string, string>();
  const sources = skill.installs.filter(i => !i.archiveDir);
  const single = sources.length === 1;
  const project = skill.projectPath?.split(/[\\/]/).pop();
  const sourceLabel = (i: SkillInstall) => [
    project, i.agentKey === "workspace" ? "" : i.agent, i.version && `v${i.version}`,
  ].filter(Boolean).map(s => escape(s!)).join(" · ");
  box.innerHTML = `
    <div class="modal-title">
      <span>${project ? "安装到 Agent 全局目录" : "安装到其他 Agent"}</span>
      <button class="quiet-btn" data-paths aria-pressed="false" title="查看完整路径">${icon("folder")}路径</button>
      <button class="quiet-btn" data-close aria-label="关闭" title="关闭">${icon("close", 17)}</button>
    </div>
    <div class="install-source">
      <strong title="${escape(skill.name)}">${escape(skill.name)}</strong>
      <span>来自</span>
      ${single ? `<span title="${escape(first.dirPath)}">${sourceLabel(first)}</span>` : ""}
      <select id="install-source" aria-label="安装来源" ${single ? "hidden" : ""}>
        ${sources.map(i => `<option value="${escape(i.dirPath)}" ${i.dirPath === first.dirPath ? "selected" : ""}>${sourceLabel(i)}${sources.some(other => other !== i && other.agent === i.agent) ? ` · ${escape(i.dirPath)}` : ""}</option>`).join("")}
      </select>
    </div>
    <div class="install-path"></div>
    <div class="install-targets" role="group" aria-label="目标 Agent"></div>
    <div class="install-warning" role="status"></div>
    <div class="install-hint" role="status"></div>
    <div class="install-actions">
      <div class="install-modes" role="group" aria-label="安装方式">
        <label title="复制 Skill 文件，两个副本互不影响"><input type="radio" name="mode" value="copy" checked>${icon("copy",14)}独立复制</label>
        <label title="两端共用同一份文件"><input type="radio" name="mode" value="link">${icon("link",14)}共享链接</label>
      </div>
      <button class="reuse-btn install-action" id="confirm-install" disabled>安装</button>
    </div>`;
  document.body.appendChild(box);
  const close = box.querySelector<HTMLButtonElement>("[data-close]")!;
  const source = box.querySelector<HTMLSelectElement>("select")!;
  const targets = box.querySelector<HTMLElement>(".install-targets")!;
  const warning = box.querySelector<HTMLElement>(".install-warning")!;
  const hint = box.querySelector<HTMLElement>(".install-hint")!;
  const copy = box.querySelector<HTMLInputElement>('[value="copy"]')!;
  const link = box.querySelector<HTMLInputElement>('[value="link"]')!;
  const submit = box.querySelector<HTMLButtonElement>("#confirm-install")!;
  const choices = () => Array.from(targets.querySelectorAll<HTMLInputElement>("input:checked")).map(i => i.value);
  const paths = box.querySelector<HTMLButtonElement>("[data-paths]")!;
  paths.onclick = () => {
    const visible = box.classList.toggle("show-paths");
    paths.setAttribute("aria-pressed", String(visible));
    paths.title = visible ? "隐藏路径" : "查看完整路径";
  };
  let revision = 0;
  function sync() {
    if (busy) return;
    const count = choices().length;
    targets.classList.toggle("quick-enabled", !!project && !count && copy.checked);
    submit.disabled = !count;
    submit.textContent = count ? `安装 (${count})` : "安装";
    hint.textContent = link.checked ? "两端共享整个源目录，移动或删除来源会使链接失效。" : "";
  }
  async function preview() {
    const request = ++revision;
    targets.textContent = "正在检查本地文件和目标目录…";
    warning.textContent = "";
    source.title = source.value;
    box.querySelector<HTMLElement>(".install-path")!.textContent = source.value;
    copy.checked = true;
    link.disabled = true;
    sync();
    try {
      const options = await invoke<Options>("install_options", { skillId: skill.id, sourceDir: source.value });
      if (dialog !== box || request !== revision) return;
      labels.clear();
      for (const t of options.targets) labels.set(t.path, t.label);
      targets.innerHTML = options.targets.map(t => `
        <div class="target-cell">
        <label class="install-target" title="${escape(t.path)}">
          <input type="checkbox" value="${escape(t.key)}" ${t.blocked ? "disabled" : ""}>
          <span>${escape(t.label)}</span>
          ${t.blocked || t.newRoot ? `<em>${escape(t.blocked ?? "新建目录")}</em>` : ""}
          <small class="install-path">${escape(t.path)}</small>
        </label>
        ${project && !t.blocked ? `<button type="button" class="mini-btn primary" data-quick-install="${escape(t.key)}" aria-label="安装到 ${escape(t.label)}" title="独立复制到 ${escape(t.path)}">安装</button>` : ""}
        </div>`).join("");
      targets.querySelectorAll<HTMLButtonElement>("[data-quick-install]").forEach(button => {
        button.onclick = () => {
          if (copy.checked && !choices().length) void install([button.dataset.quickInstall!]);
        };
      });
      warning.textContent = options.warnings.join(" ");
      link.disabled = options.linkBlocked;
      sync();
    } catch (error) {
      if (dialog !== box || request !== revision) return;
      targets.textContent = "无法安装所选来源";
      warning.textContent = String(error);
    }
  }
  source.onchange = preview;
  box.onchange = sync;
  close.onclick = dismissInstallDialog;
  box.oncancel = e => { e.preventDefault(); if (!busy) dismissInstallDialog(); };
  box.onclick = e => {
    if (e.target !== box || busy) return;
    const rect = box.getBoundingClientRect();
    if (e.clientX < rect.left || e.clientX > rect.right || e.clientY < rect.top || e.clientY > rect.bottom) {
      dismissInstallDialog();
    }
  };
  submit.onclick = () => install(choices());
  async function install(targetKeys: string[]) {
    if (busy || !targetKeys.length) return;
    busy = true;
    const mode = link.checked ? "link" : "copy";
    box.querySelectorAll<HTMLInputElement>("input, select, button").forEach(el => { el.disabled = true; });
    submit.textContent = "正在安装…";
    try {
      const result = await invoke<Outcome>("install_skill", {
        skillId: skill.id, sourceDir: source.value, targetKeys, mode,
      });
      onReport(result.report);
      if (dialog !== box) return;
      box.innerHTML = `
        <div class="modal-title">${result.installed.length ? `已安装到 ${result.installed.length} 处` : "未完成安装"}</div>
        <div class="install-name">${escape(skill.name)}</div>
        <div class="install-results">
          ${result.installed.map(p => `<button class="install-result" title="打开 ${escape(p)}" data-path="${escape(p)}">${icon("folder")}${escape(labels.get(p) ?? p)} ${icon("external",13)}</button>`).join("")}
          ${result.failed.map(e => `<div class="install-warning">${escape(e)}</div>`).join("")}
        </div>
        ${result.installed.length ? '<p class="install-hint">请在目标 Agent 的新会话中查看，未显示时可重启该 Agent。</p>' : ""}
        <div class="install-actions"><button class="reuse-btn install-action" data-finish>完成</button></div>`;
      box.querySelectorAll<HTMLButtonElement>("[data-path]").forEach(el => {
        el.onclick = () => invoke("open_folder", {path: el.dataset.path}).catch(e => {
          el.textContent = String(e);
        });
      });
      const done = box.querySelector<HTMLButtonElement>("[data-finish]")!;
      done.onclick = dismissInstallDialog;
      done.focus();
    } catch (e) {
      if (dialog !== box) return;
      close.disabled = false;
      paths.disabled = false;
      source.disabled = false;
      copy.disabled = false;
      targets.textContent = "未能完成安装，请重新扫描后再试。";
      warning.textContent = String(e);
      submit.textContent = "安装失败";
    } finally {
      busy = false;
    }
  }
  box.showModal();
  preview();
}
