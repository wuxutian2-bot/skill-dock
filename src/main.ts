import "./styles.css";
import { renderUpdate, startUpdates, updating } from "./update";
import { icon } from "./icons";
import { openInstallDialog, installDialogActive, dismissInstallDialog, installing } from "./install";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { marked } from "marked";
import DOMPurify from "dompurify";
import type {
  AppSettings,
  DeleteSkillResult,
  GithubLookupResult,
  ScanReport,
  SkillEntry,
} from "./types";

marked.setOptions({
  breaks: true,
  gfm: true,
});

interface UiState {
  expanded: boolean;
  scanning: boolean;
  report: ScanReport | null;
  settings: AppSettings;
  searchQuery: string;
  selectedAgent: string; // "ALL" or agent name
  scope: string;
  projectGithubId: string | null;
  selectedSkillId: string | null;
  activeTab: "github" | "local";
  githubCache: Record<string, GithubLookupResult>;
  showBindInput: boolean;
  showSettings: boolean;
  deleteModalSkillId: string | null;
  deleteSelectedPaths: string[];
  deleteMoveToTrash: boolean;
  deleting: boolean;
  toastText: string | null;

  // Translation state
  showOriginalSummary: boolean;
  showOriginalDoc: boolean;
  ghDescZhCache: Record<string, string>;
  docZhCache: Record<string, string>;
  docTranslateError: Record<string, string>;
  batchTranslating: boolean;
  batchDone: number;
  batchTotal: number;
}

const state: UiState = {
  expanded: false,
  scanning: false,
  report: null,
  settings: {
    deepScan: true,
    customDirs: [],
    hoverExpand: false,
    pinned: false,
    pillX: null,
    hotkey: "Alt+S",
    autoTranslateZh: true,
    aiApiBase: "",
    aiApiKey: "",
    aiModel: "",
  },
  searchQuery: "",
  selectedAgent: "ALL",
  scope: "all",
  projectGithubId: null,
  selectedSkillId: null,
  activeTab: "github",
  githubCache: {},
  showBindInput: false,
  showSettings: false,
  deleteModalSkillId: null,
  deleteSelectedPaths: [],
  deleteMoveToTrash: true,
  deleting: false,
  toastText: null,

  showOriginalSummary: false,
  showOriginalDoc: false,
  ghDescZhCache: {},
  docZhCache: {},
  docTranslateError: {},
  batchTranslating: false,
  batchDone: 0,
  batchTotal: 0,
};

let toastTimer: number | null = null;
let hoverTimer: number | null = null;
let batchCancelRequested = false;
let autoBatchRunning = false;
const inflightGithubIds = new Set<string>();
const inflightSummaryIds = new Set<string>();
const inflightDocKeys = new Set<string>();
const inflightGhDescRepos = new Set<string>();
const rootEl = document.getElementById("app")!;

const AGENT_COLORS: Record<string, { bg: string; fg: string; dot: string }> = {
  Agents: { bg: "rgba(99, 102, 241, 0.18)", fg: "#c7d2fe", dot: "#818cf8" },
  Claude: { bg: "rgba(245, 158, 11, 0.18)", fg: "#fde68a", dot: "#fbbf24" },
  Codex: { bg: "rgba(16, 185, 129, 0.18)", fg: "#a7f3d0", dot: "#34d399" },
  Qoder: { bg: "rgba(168, 85, 247, 0.18)", fg: "#e9d5ff", dot: "#c084fc" },
  "CC-Switch": { bg: "rgba(100, 116, 139, 0.24)", fg: "#cbd5e1", dot: "#94a3b8" },
  Antigravity: { bg: "rgba(56, 189, 248, 0.18)", fg: "#bae6fd", dot: "#38bdf8" },
  "Antigravity 内置": { bg: "rgba(14, 165, 233, 0.18)", fg: "#7dd3fc", dot: "#0ea5e9" },
  Cursor: { bg: "rgba(236, 72, 153, 0.18)", fg: "#fbcfe8", dot: "#f472b6" },
  自定义目录: { bg: "rgba(20, 184, 166, 0.18)", fg: "#99f6e4", dot: "#2dd4bf" },
};

function getAgentColor(agent: string) {
  if (AGENT_COLORS[agent]) return AGENT_COLORS[agent];
  if (agent.startsWith("Antigravity")) {
    return { bg: "rgba(56, 189, 248, 0.16)", fg: "#bae6fd", dot: "#38bdf8" };
  }
  return { bg: "rgba(148, 163, 184, 0.18)", fg: "#e2e8f0", dot: "#94a3b8" };
}

function escapeHtml(text: string): string {
  return text
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

function needsZh(text: string): boolean {
  let cjk = 0;
  let ascii = 0;
  for (let i = 0; i < text.length; i++) {
    const code = text.charCodeAt(i);
    if (code >= 0x4e00 && code <= 0x9fff) cjk++;
    else if ((code >= 65 && code <= 90) || (code >= 97 && code <= 122)) ascii++;
  }
  if (ascii < 12) return false;
  return (cjk * 100) / (cjk + ascii) < 12;
}

function renderSafeMarkdown(md: string, localProject: boolean): string {
  const rawHtml = marked.parse(md) as string;
  return DOMPurify.sanitize(rawHtml, {
    USE_PROFILES: { html: true },
    ADD_ATTR: ["target"],
    ...(localProject ? {
      FORBID_TAGS: ["img", "video", "audio", "source", "style"],
      FORBID_ATTR: ["style", "src", "srcset", "poster", "background"],
    } : {}),
  });
}

function showToast(msg: string) {
  state.toastText = msg;
  renderToastOnly();
  if (toastTimer !== null) window.clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => {
    state.toastText = null;
    renderToastOnly();
  }, 2400);
}

function renderToastOnly() {
  const existing = document.querySelector(".toast");
  if (existing) existing.remove();
  if (state.toastText && state.expanded) {
    const panel = document.querySelector(".island-panel");
    if (panel) {
      const div = document.createElement("div");
      div.className = "toast";
      div.textContent = state.toastText;
      panel.appendChild(div);
    }
  }
}

function projectTitle(path: string): string {
  return path.split(/[\\/]/).pop() || path;
}

function scopeMatches(skill: SkillEntry): boolean {
  switch (state.scope) {
    case "all": return true;
    case "global": return !skill.projectPath;
    case "projects": return !!skill.projectPath;
    case "vendor": return !!skill.thirdParty;
    default: return skill.projectPath === state.scope;
  }
}

function activeTabFor(skill: SkillEntry): "github" | "local" {
  if (!skill.projectPath) return state.activeTab;
  return state.projectGithubId === skill.id ? "github" : "local";
}

function getFilteredSkills(): SkillEntry[] {
  if (!state.report) return [];
  const q = state.searchQuery.trim().toLowerCase();
  return state.report.skills.filter((s) => {
    if (!scopeMatches(s)) return false;
    if (state.selectedAgent !== "ALL" && !matchesAgent(s, state.selectedAgent)) {
      return false;
    }
    if (!q) return true;
    const hay = [
      s.name,
      s.slug,
      s.description,
      s.descriptionZh ?? "",
      s.agents.join(" "), s.agents.includes("Agents") ? "Codex" : "",
      s.cachedGithubRepo ?? "",
      s.explicitGithubRepos.join(" "),
      s.primaryPath,
      s.projectPath ?? "",
      s.thirdParty ? "第三方" : s.projectPath ? "项目" : "全局",
      s.comparison ?? "",
      s.installs.some(i => i.builtin) ? "内置 原生" : "",
      ...s.installs.map(i => i.dirPath),
    ]
      .join(" ")
      .toLowerCase();
    return hay.includes(q);
  });
}

function getSelectedSkill(filtered: SkillEntry[]): SkillEntry | null {
  if (filtered.length === 0) return null;
  if (state.selectedSkillId) {
    const hit = filtered.find((s) => s.id === state.selectedSkillId);
    if (hit) return hit;
  }
  return filtered[0];
}

function countUntranslatedSkills(): number {
  if (!state.report) return 0;
  return state.report.skills.filter((s) => !s.projectPath && s.needsTranslation && !s.descriptionZh).length;
}

async function loadSettings() {
  try {
    state.settings = await invoke<AppSettings>("get_settings");
  } catch (err) {
    console.error("loadSettings error", err);
  }
}

let rescanPending = false;
async function runScan(notify = false, quick = false) {
  if (state.deleting || installing()) return;
  if (state.scanning) { rescanPending = true; return; }
  dismissInstallDialog();
  if (state.deleteModalSkillId) closeDeleteModal();
  state.scanning = true;
  if (state.expanded) {
    syncHeaderUi();
  } else {
    renderPill();
  }
  try {
    const rep = await invoke<ScanReport>("scan_skills", { deep: !quick && state.settings.deepScan !== false });
    state.report = rep;
    reconcileFilters();
    if (!state.selectedSkillId && rep.skills.length > 0) {
      state.selectedSkillId = rep.skills[0].id;
    }
    if (rep.deepLimited) {
      showToast("已达到深度扫描上限，可将遗漏的项目添加到额外扫描目录");
    } else if (notify) {
      showToast(`扫描完成：共 ${rep.totalUnique} 个去重 Skill（${rep.totalInstalls} 处安装）`);
    }
  } catch (err) {
    showToast(`扫描失败：${String(err)}`);
  } finally {
    state.scanning = false;
    if (rescanPending) {
      rescanPending = false;
      void runScan(true);
      return;
    }
    if (!state.expanded) {
      renderPill();
    } else if (!document.querySelector(".island-panel")) {
      mountPanel(false);
    } else {
      syncHeaderUi();
      syncFilterBar({ preserveScroll: true });
      updateListAndDetailOnly({ resetListScroll: false, resetDetailScroll: false });
      if (state.showSettings) {
        syncSettingsModal();
      }
    }
    if (state.expanded) {
      const filtered = getFilteredSkills();
      const sel = getSelectedSkill(filtered);
      if (sel) {
        onSkillSelected(sel);
      }
      if (state.settings.autoTranslateZh) {
        autoTranslateInitialBatch();
      }
    }
  }
}

function renderSkillCardBadgesHtml(skill: SkillEntry): string {
  const ghIndicator =
    skill.cachedGithubRepo || skill.explicitGithubRepos.length > 0
      ? `<span class="gh-mini-badge" title="${escapeHtml(
          skill.cachedGithubRepo ?? skill.explicitGithubRepos[0]
        )}">GH</span>`
      : "";
  const langBadge = skill.needsTranslation && !skill.descriptionZh
    ? `<span class="lang-mini-badge" title="英文简介">EN</span>`
    : "";
  return `${langBadge}${ghIndicator}`;
}

function updateSkillCardInPlace(skill: SkillEntry) {
  const card = document.querySelector<HTMLElement>(
    `#skill-list [data-skill-id="${CSS.escape(skill.id)}"]`
  );
  if (!card) return;
  const descEl = card.querySelector<HTMLElement>(".skill-desc");
  if (descEl) {
    descEl.textContent = skill.descriptionZh ?? skill.description;
  }
  const badgesEl = card.querySelector<HTMLElement>(".skill-badges-right");
  if (badgesEl) {
    badgesEl.innerHTML = renderSkillCardBadgesHtml(skill);
  }
}

async function translateSkillSummary(skill: SkillEntry, force = false): Promise<boolean> {
  if (!skill.needsTranslation) return false;
  if (!force && skill.descriptionZh) return true;
  if (inflightSummaryIds.has(skill.id)) return false;
  inflightSummaryIds.add(skill.id);
  try {
    const zh = await invoke<string>("translate_text", {
      text: skill.description,
      force,
    });
    skill.descriptionZh = zh;
    // Update the card text and badges in-place without losing scroll or focus
    updateSkillCardInPlace(skill);
    updateTranslateHeaderBtn();
    if (state.selectedSkillId === skill.id) {
      updateDetailSummaryInPlace(skill);
    }
    return true;
  } catch {
    return false;
  } finally {
    inflightSummaryIds.delete(skill.id);
  }
}

async function autoTranslateInitialBatch() {
  if (autoBatchRunning || state.batchTranslating || !state.report) return;
  const targets = getFilteredSkills()
    .filter((s) => !s.projectPath && s.needsTranslation && !s.descriptionZh)
    .slice(0, 12);
  if (targets.length === 0) return;

  autoBatchRunning = true;
  try {
    for (const s of targets) {
      if (!state.expanded || !state.settings.autoTranslateZh || state.batchTranslating) break;
      await translateSkillSummary(s, false);
    }
  } finally {
    autoBatchRunning = false;
    updateTranslateHeaderBtn();
  }
}

async function startBatchTranslateAll() {
  if (!state.report) return;
  if (state.batchTranslating) {
    batchCancelRequested = true;
    showToast("正在停止批量翻译...");
    return;
  }
  const pending = state.report.skills.filter((s) => !s.projectPath && s.needsTranslation && !s.descriptionZh);
  if (pending.length === 0) {
    showToast("所有英文 Skill 简介已全部翻译并缓存！");
    return;
  }

  state.batchTranslating = true;
  state.batchDone = 0;
  state.batchTotal = pending.length;
  batchCancelRequested = false;
  updateTranslateHeaderBtn();

  let successCount = 0;
  for (const skill of pending) {
    if (batchCancelRequested) break;
    const ok = await translateSkillSummary(skill, false);
    if (ok) successCount++;
    state.batchDone++;
    updateTranslateHeaderBtn();
  }

  state.batchTranslating = false;
  updateTranslateHeaderBtn();
  if (batchCancelRequested) {
    showToast(`已暂停翻译，本次已缓存 ${successCount} 条中文简介`);
  } else {
    showToast(`批量翻译完成：共翻译并缓存 ${successCount} 条中文简介`);
  }
}

function updateTranslateHeaderBtn() {
  const btn = document.getElementById("btn-batch-translate");
  if (!btn) return;
  const rem = countUntranslatedSkills();
  btn.hidden = !state.batchTranslating && rem === 0;
  if (state.batchTranslating) {
    btn.classList.add("active");
    btn.textContent = `译 ${state.batchDone}/${state.batchTotal}`;
    btn.title = "点击暂停批量翻译";
  } else {
    btn.classList.remove("active");
    btn.textContent = `翻译 (${rem})`;
    btn.title = rem > 0 ? `一键翻译剩余 ${rem} 个英文 Skill 简介并永久缓存` : "所有英文简介均已缓存为中文";
  }
}

function isDocCurrentlyDisplayed(docKey: string): boolean {
  const selected = getSelectedSkill(getFilteredSkills());
  if (!selected) return false;
  return getCurrentDocInfo(selected)?.key === docKey;
}

async function ensureDocTranslated(docKey: string, markdown: string, force = false) {
  if (!needsZh(markdown)) return;
  if (!force && state.docZhCache[docKey]) return;
  if (inflightDocKeys.has(docKey)) return;

  inflightDocKeys.add(docKey);
  delete state.docTranslateError[docKey];
  if (isDocCurrentlyDisplayed(docKey)) {
    renderDetailOnly({ resetScroll: false });
  }

  try {
    const zh = await invoke<string>("translate_markdown", {
      markdown,
      force,
    });
    state.docZhCache[docKey] = zh;
  } catch (err) {
    state.docTranslateError[docKey] = `翻译失败：${String(err)}`;
  } finally {
    inflightDocKeys.delete(docKey);
    if (isDocCurrentlyDisplayed(docKey)) {
      renderDetailOnly({ resetScroll: false });
    }
  }
}

async function ensureGithubDescTranslated(repoFullName: string, desc: string) {
  if (!needsZh(desc)) return;
  if (state.ghDescZhCache[repoFullName]) return;
  if (inflightGhDescRepos.has(repoFullName)) return;
  inflightGhDescRepos.add(repoFullName);
  try {
    const zh = await invoke<string>("translate_text", { text: desc, force: false });
    state.ghDescZhCache[repoFullName] = zh;
    const selected = getSelectedSkill(getFilteredSkills());
    const gh = selected ? state.githubCache[selected.id] : undefined;
    if (selected && gh?.primary?.fullName === repoFullName && activeTabFor(selected) === "github" && !state.showOriginalDoc) {
      const descEl = document.querySelector<HTMLElement>("#detail-scroll .gh-desc");
      if (descEl) {
        descEl.textContent = zh;
      }
    }
  } catch {
    // ignore silently
  } finally {
    inflightGhDescRepos.delete(repoFullName);
  }
}

function getCurrentDocInfo(skill: SkillEntry): { key: string; markdown: string } | null {
  const gh = state.githubCache[skill.id];
  if (activeTabFor(skill) === "github") {
    if (gh?.status === "found" && gh.primary && gh.readmeMarkdown) {
      return {
        key: `gh:${gh.primary.fullName}:${gh.readmeMarkdown.length}`,
        markdown: gh.readmeMarkdown,
      };
    }
    if (gh) {
      return {
        key: `local:${skill.id}:${skill.localMarkdown.length}`,
        markdown: skill.localMarkdown,
      };
    }
    return null;
  }
  return {
    key: `local:${skill.id}:${skill.localMarkdown.length}`,
    markdown: skill.localMarkdown,
  };
}

function triggerAutoTranslateForCurrentSkill(skill: SkillEntry) {
  if (skill.projectPath || !state.settings.autoTranslateZh) return;
  if (skill.needsTranslation && !skill.descriptionZh) {
    translateSkillSummary(skill, false);
  }
  const gh = state.githubCache[skill.id];
  if (gh?.primary?.description && needsZh(gh.primary.description)) {
    ensureGithubDescTranslated(gh.primary.fullName, gh.primary.description);
  }
  if (!state.showOriginalDoc) {
    const doc = getCurrentDocInfo(skill);
    if (doc && needsZh(doc.markdown)) {
      ensureDocTranslated(doc.key, doc.markdown, false);
    }
  }
}

function onSkillSelected(skill: SkillEntry) {
  state.selectedSkillId = skill.id;
  state.showBindInput = false;
  state.showOriginalSummary = false;
  state.showOriginalDoc = false;
  if (state.projectGithubId !== skill.id) state.projectGithubId = null;
  if (!skill.projectPath) ensureGithubLoaded(skill.id, false);
  triggerAutoTranslateForCurrentSkill(skill);
}

function applyExpandedView(expand: boolean) {
  const alreadyMounted = expand
    ? Boolean(document.querySelector(".island-panel"))
    : Boolean(document.querySelector(".pill-shell"));
  if (state.expanded === expand && alreadyMounted) {
    return;
  }

  state.expanded = expand;
  if (!expand) {
    dismissInstallDialog();
    state.showSettings = false;
    state.showBindInput = false;
    state.deleteModalSkillId = null;
    state.deleteSelectedPaths = [];
    renderPill();
    return;
  }

  mountPanel(true);
  const input = document.getElementById("search-input") as HTMLInputElement | null;
  if (input) input.focus();
  const filtered = getFilteredSkills();
  const sel = getSelectedSkill(filtered);
  if (sel) {
    onSkillSelected(sel);
  }
  if (state.settings.autoTranslateZh) {
    autoTranslateInitialBatch();
  }
}

async function setExpanded(expand: boolean) {
  await invoke("set_island_expanded", { expanded: expand });
  applyExpandedView(expand);
}

async function ensureGithubLoaded(skillId: string, forceRefresh: boolean) {
  if (!forceRefresh && state.githubCache[skillId]) {
    const skill = state.report?.skills.find((s) => s.id === skillId);
    if (skill) triggerAutoTranslateForCurrentSkill(skill);
    return;
  }
  if (!forceRefresh && inflightGithubIds.has(skillId)) {
    return;
  }
  inflightGithubIds.add(skillId);
  if (state.selectedSkillId === skillId) {
    renderDetailOnly({ resetScroll: false });
  }
  try {
    const res = await invoke<GithubLookupResult>("lookup_skill_github", {
      skillId,
      forceRefresh,
    });
    if (!state.report?.skills.some((s) => s.id === skillId)) return;
    state.githubCache[skillId] = res;
    if (state.report && res.primary) {
      const target = state.report.skills.find((s) => s.id === skillId);
      if (target) {
        target.cachedGithubRepo = res.primary.fullName;
        target.cachedGithubStars = res.primary.stars;
        updateSkillCardInPlace(target);
      }
    }
  } catch (err) {
    showToast(`GitHub 检索出错：${String(err)}`);
  } finally {
    inflightGithubIds.delete(skillId);
    if (state.expanded && state.selectedSkillId === skillId) {
      renderDetailOnly({ resetScroll: false });
      const skill = state.report?.skills.find((s) => s.id === skillId);
      if (skill) {
        triggerAutoTranslateForCurrentSkill(skill);
      }
    }
  }
}

async function handleBindRepo(skillId: string, repoInput: string) {
  if (!repoInput.trim()) return;
  inflightGithubIds.add(skillId);
  state.showBindInput = false;
  if (state.selectedSkillId === skillId) {
    renderDetailOnly({ resetScroll: false });
  }
  try {
    const res = await invoke<GithubLookupResult>("bind_skill_github", {
      skillId,
      repoInput: repoInput.trim(),
    });
    if (!state.report?.skills.some((s) => s.id === skillId)) return;
    state.githubCache[skillId] = res;
    if (state.report) {
      const target = state.report.skills.find((s) => s.id === skillId);
      if (target) {
        target.hasManualBinding = true;
        if (res.primary) {
          target.cachedGithubRepo = res.primary.fullName;
          target.cachedGithubStars = res.primary.stars;
        }
        updateSkillCardInPlace(target);
      }
    }
    showToast(`已绑定并加载 ${res.primary?.fullName ?? repoInput}`);
  } catch (err) {
    showToast(String(err));
  } finally {
    inflightGithubIds.delete(skillId);
    if (state.expanded && state.selectedSkillId === skillId) {
      renderDetailOnly({ resetScroll: false });
      const skill = state.report?.skills.find((s) => s.id === skillId);
      if (skill) triggerAutoTranslateForCurrentSkill(skill);
    }
  }
}

async function handleUnbindRepo(skillId: string) {
  try {
    await invoke("unbind_skill_github", { skillId });
    delete state.githubCache[skillId];
    if (state.report) {
      const target = state.report.skills.find((s) => s.id === skillId);
      if (target) {
        target.hasManualBinding = false;
        target.cachedGithubRepo = null;
        target.cachedGithubStars = null;
        updateSkillCardInPlace(target);
      }
    }
    showToast("已解除绑定，正在重新检索 GitHub...");
    ensureGithubLoaded(skillId, true);
  } catch (err) {
    showToast(`解除绑定失败：${String(err)}`);
  }
}

async function copyText(text: string, label: string) {
  try {
    await invoke("copy_to_clipboard", { text });
    showToast(`已复制${label}`);
  } catch {
    try {
      await navigator.clipboard.writeText(text);
      showToast(`已复制${label}`);
    } catch (e) {
      showToast(`复制失败：${String(e)}`);
    }
  }
}

async function openUrl(url: string) {
  try {
    await invoke("open_external_url", { url });
  } catch (err) {
    showToast(`打开链接失败：${String(err)}`);
  }
}

async function openLocalFolder(path: string) {
  try {
    await invoke("open_folder", { path });
  } catch (err) {
    showToast(`打开目录失败：${String(err)}`);
  }
}

function buildCrossAgentPrompt(skill: SkillEntry, gh?: GithubLookupResult): string {
  const summary = skill.descriptionZh ?? skill.description;
  if (skill.installs.some(i => i.archiveDir && i.dirPath === skill.primaryPath)) {
    return `请参考以下 ${skill.name} 的内置 Skill 文档。配套文件位于应用包内，可能无法直接读取。\n\n${skill.localMarkdown}`;
  }
  const lines = [`请在本次任务中优先读取本机 SKILL.md，并按需查阅同目录的配套文件。`, `- Skill 名称：${skill.name}`];
  if (gh?.primary && gh.source !== "search") {
    lines.push(`- GitHub 仓库与详解：${gh.primary.htmlUrl}`);
  }
  lines.push(`- 本机 SKILL.md 路径：${skill.primarySkillMd}`);
  lines.push(`- 功能简介：${summary}`);
  return lines.join("\n");
}

function buildInstallCommand(skill: SkillEntry, gh?: GithubLookupResult): string {
  if (gh?.primary) {
    return `npx skills add ${gh.primary.fullName}`;
  }
  return `npx skills find ${skill.slug}`;
}

function renderPill() {
  const count = state.report?.totalUnique ?? 0;
  rootEl.innerHTML = `
    <div class="pill-shell" id="pill-shell" title="点击展开 Skill 灵动岛">
      <div class="pill-drag" id="pill-drag" title="按住拖动灵动岛位置">
        <svg width="10" height="14" viewBox="0 0 10 14" fill="currentColor">
          <circle cx="3" cy="3" r="1.1"/><circle cx="7" cy="3" r="1.1"/>
          <circle cx="3" cy="7" r="1.1"/><circle cx="7" cy="7" r="1.1"/>
          <circle cx="3" cy="11" r="1.1"/><circle cx="7" cy="11" r="1.1"/>
        </svg>
      </div>
      <div class="pill-main" id="pill-trigger">
        <span class="pulse-dot"></span>
        <span class="pill-title">Skill 灵动岛</span>
        <span class="pill-count">${state.scanning && !state.report ? "..." : count}</span>
      </div>
      <span id="pill-update" hidden></span>
      ${state.settings.hotkey ? `<span class="pill-kbd">${escapeHtml(state.settings.hotkey)}</span>` : ""}
    </div>
  `;

  renderUpdate();
  const dragEl = document.getElementById("pill-drag");
  if (dragEl) {
    dragEl.addEventListener("mousedown", async (e) => {
      e.stopPropagation();
      try {
        await getCurrentWindow().startDragging();
        window.setTimeout(() => {
          invoke("save_pill_position").catch(() => {});
        }, 120);
      } catch {
        // ignore drag error
      }
    });
  }

  const shellEl = document.getElementById("pill-shell");
  if (shellEl) {
    shellEl.addEventListener("click", (e) => {
      if ((e.target as HTMLElement).closest("#pill-drag")) return;
      setExpanded(true);
    });

    shellEl.addEventListener("mouseenter", () => {
      if (!state.settings.hoverExpand) return;
      if (hoverTimer !== null) window.clearTimeout(hoverTimer);
      hoverTimer = window.setTimeout(() => {
        if (!state.expanded) setExpanded(true);
      }, 220);
    });

    shellEl.addEventListener("mouseleave", () => {
      if (hoverTimer !== null) {
        window.clearTimeout(hoverTimer);
        hoverTimer = null;
      }
    });
  }
}

function projectBadge(skill: SkillEntry, interactive = false): string {
  if (!skill.projectPath) return interactive ? '<span class="scope-global">全局</span>' : "";
  const tag = interactive ? "button" : "span";
  const path = escapeHtml(skill.projectPath);
  const label = skill.thirdParty ? "第三方" : "项目";
  return `<${tag} class="project-tag${skill.thirdParty ? " vendor" : ""}" title="${path}"
    ${interactive ? `data-open-folder="${path}"` : ""}>${icon("folder",12)}${label} · ${escapeHtml(projectTitle(skill.projectPath))}</${tag}>`;
}

function compareBadge(skill: SkillEntry): string {
  return skill.comparison ? `<span class="doc-comparison" title="仅对比同名或同标识的 SKILL.md 正文和元数据，不含脚本和附件">${escapeHtml(skill.comparison)}</span>` : "";
}

function renderSkillListHtml(filtered: SkillEntry[], selectedId: string | null): string {
  if (state.scanning && !state.report) {
    return `<div class="empty-state">正在扫描…</div>`;
  }
  if (filtered.length === 0) {
    return `<div class="empty-state">没有匹配的 Skill</div>`;
  }
  return filtered
    .map((skill) => {
      const isSelected = skill.id === selectedId;
      const agents = skill.agents.filter(a => a !== "项目目录");
      const shownAgents = agents.slice(0, skill.projectPath ? 2 : 3);
      const rest = agents.length - shownAgents.length;
      const project = projectBadge(skill) + (skill.projectPath ? compareBadge(skill) : "");
      const agentBadges = shownAgents
        .map((a) => {
          const c = getAgentColor(a);
          const builtin = skill.installs.some(i => i.agent === a && i.builtin);
          return `<span class="agent-tag" style="background:${c.bg};color:${c.fg}">${escapeHtml(a)}${builtin ? " 内置" : ""}</span>`;
        })
        .join("");
      const moreBadge =
        rest > 0
          ? `<span class="agent-tag" style="background:rgba(255,255,255,0.08);color:#94a3b8">+${rest}</span>`
          : "";
      const displayDesc = skill.descriptionZh ?? skill.description;

      return `
        <button class="skill-card ${isSelected ? "selected" : ""}" data-skill-id="${escapeHtml(skill.id)}">
          <div class="skill-card-top">
            <span class="skill-name">${escapeHtml(skill.name)}</span>
            <span class="skill-badges-right">${renderSkillCardBadgesHtml(skill)}</span>
          </div>
          <div class="skill-desc">${escapeHtml(displayDesc)}</div>
          <div class="agent-tags">${project}${agentBadges}${moreBadge}</div>
        </button>
      `;
    })
    .join("");
}

function renderMarkdownWithTranslationBanner(
  docKey: string,
  originalMd: string,
  label: string
): string {
  const isEnglish = needsZh(originalMd);
  const translatedMd = state.docZhCache[docKey];
  const isTranslating = inflightDocKeys.has(docKey);
  const err = state.docTranslateError[docKey];

  let bannerHtml = "";
  let mdToRender = originalMd;

  if (isEnglish && isTranslating) {
    bannerHtml = `<div class="translate-banner" role="status">正在翻译 ${escapeHtml(label)}…</div>`;
  } else if (isEnglish && translatedMd && !state.showOriginalDoc) {
    mdToRender = translatedMd;
  } else if (isEnglish && !translatedMd && err) {
    bannerHtml = `<div class="translate-banner" role="alert">
      <span>${escapeHtml(err)}</span>
      <button class="mini-btn" id="btn-translate-doc-now">重试</button>
    </div>`;
  }

  return `${bannerHtml}<div class="md-body">${renderSafeMarkdown(mdToRender, docKey.startsWith("local:project:"))}</div>`;
}

function renderSummaryHtml(skill: SkillEntry) {
  const summaryText =
    skill.descriptionZh && !state.showOriginalSummary
      ? skill.descriptionZh
      : skill.description;
  const summaryToggleHtml = skill.needsTranslation
    ? skill.descriptionZh
      ? `<button class="summary-orig-toggle" id="btn-toggle-summary-lang">${
          state.showOriginalSummary ? "中文" : "原文"
        }</button>`
      : `<button class="summary-orig-toggle" id="btn-translate-summary-now">翻译</button>`
    : "";
  return `${escapeHtml(summaryText)}${summaryToggleHtml}`;
}

function renderDetailHtml(skill: SkillEntry | null): string {
  if (!skill) {
    return `<div class="empty-state">请选择 Skill</div>`;
  }

  const gh = state.githubCache[skill.id];
  const loading = inflightGithubIds.has(skill.id);
  const activeTab = activeTabFor(skill);
  const docInfo = getCurrentDocInfo(skill);
  const docIsEnglish = docInfo ? needsZh(docInfo.markdown) : false;
  const docTranslated = docInfo ? Boolean(state.docZhCache[docInfo.key]) : false;

  const installPills = skill.installs
    .filter(inst => inst.agentKey !== "workspace")
    .map((inst) => {
      const c = getAgentColor(inst.agent);
      const linkMark = inst.isLink ? icon("link", 12) : "";
      return `
        <button class="install-pill" data-open-folder="${escapeHtml(inst.archiveDir ?? inst.dirPath)}" title="${escapeHtml(inst.dirPath)}">
          <span class="chip-dot" style="background:${c.dot}"></span>
          <span>${escapeHtml(inst.agentKey === "agents" && !skill.projectPath ? "Agents · Codex 共享" : inst.agent)}${inst.builtin ? " 内置" : ""}${linkMark}</span>
        </button>
      `;
    })
    .join("");

  let bodyHtml = "";
  if (activeTab === "github") {
    const bindRowHtml = state.showBindInput
      ? `
        <div class="bind-row">
          <input id="bind-repo-input" class="bind-input" placeholder="输入 owner/repo 或 https://github.com/owner/repo" value="${escapeHtml(
            gh?.primary?.fullName ?? ""
          )}" />
          <button class="mini-btn primary" id="btn-confirm-bind">绑定</button>
          ${
            skill.hasManualBinding
              ? `<button class="mini-btn" id="btn-unbind">解绑</button>`
              : ""
          }
        </div>
      `
      : "";

    if (loading) {
      bodyHtml = `
        ${bindRowHtml}
        <div class="gh-card" role="status" aria-label="正在查询 GitHub">
          <div class="shimmer" style="width:45%"></div>
          <div class="shimmer" style="width:85%"></div>
          <div class="shimmer" style="width:60%"></div>
        </div>
      `;
    } else if (gh && gh.status === "found" && gh.primary) {
      const repo = gh.primary;
      const repoInfo = [gh.fromCache && "本地缓存", gh.usedGhAuth && "gh 认证", ...repo.topics]
        .filter(Boolean).join(" · ");

      const candHtml =
        gh.candidates.length > 1
          ? `
            <details class="candidates-box">
              <summary class="candidates-label">切换绑定仓库 (${gh.candidates.length})</summary>
              <div class="candidates-list">
                ${gh.candidates
                  .map(
                    (c) => `
                  <button class="cand-chip ${
                    c.fullName.toLowerCase() === repo.fullName.toLowerCase() ? "active" : ""
                  }" data-bind-candidate="${escapeHtml(c.fullName)}" title="${escapeHtml(
                      c.description ?? ""
                    )}">
                    ${escapeHtml(c.fullName)} ★${c.stars}
                  </button>
                `
                  )
                  .join("")}
              </div>
            </details>
          `
          : "";

      const ghDescDisplay =
        (repo.description && !state.showOriginalDoc && state.ghDescZhCache[repo.fullName]) ||
        repo.description;

      const readmeSection = gh.readmeMarkdown
        ? renderMarkdownWithTranslationBanner(
            `gh:${repo.fullName}:${gh.readmeMarkdown.length}`,
            gh.readmeMarkdown,
            "GitHub README"
          )
        : `
          <div class="status-box">
            <p>本地 SKILL.md · 暂无 README</p>
          </div>
          ${renderMarkdownWithTranslationBanner(
            `local:${skill.id}:${skill.localMarkdown.length}`,
            skill.localMarkdown,
            "SKILL.md"
          )}
        `;

      bodyHtml = `
        ${bindRowHtml}
        <div class="gh-card">
          <div class="gh-card-top">
            <a class="gh-repo-link" data-external-url="${escapeHtml(repo.htmlUrl)}">↗ ${escapeHtml(repo.fullName)}</a>
            <div class="gh-stats">
              <span class="gh-stat-pill">★ ${repo.stars.toLocaleString()}</span>
              <span class="gh-stat-pill">⑂ ${repo.forks.toLocaleString()}</span>
              ${repo.language ? `<span class="gh-stat-pill">${escapeHtml(repo.language)}</span>` : ""}
              ${repo.license ? `<span class="gh-stat-pill">${escapeHtml(repo.license)}</span>` : ""}
            </div>
          </div>
          ${ghDescDisplay ? `<div class="gh-desc">${escapeHtml(ghDescDisplay)}</div>` : ""}
          <span class="reason-pill" title="${escapeHtml(repoInfo)}">${escapeHtml(repo.matchReason)}</span>
        </div>
        ${candHtml}
        ${readmeSection}
      `;
    } else {
      const msg = gh?.message ?? "未找到 GitHub 仓库";
      bodyHtml = `
        ${bindRowHtml}
        <div class="status-box">
          <p>${escapeHtml(msg)}</p>
          <span>本地 SKILL.md</span>
        </div>
        ${renderMarkdownWithTranslationBanner(
          `local:${skill.id}:${skill.localMarkdown.length}`,
          skill.localMarkdown,
          "SKILL.md"
        )}
      `;
    }
  } else {
    const pathsHtml = skill.installs
      .map(
        (inst) => `
        <div class="path-row">
          <div>
            <div style="font-size:11.5px;font-weight:600;color:#e2e8f0">${escapeHtml(inst.agent)}${inst.builtin ? ' <span class="ver-tag">内置 · 只读</span>' : ""}${
              inst.isLink ? ` <span class="ver-tag">软链接 → ${escapeHtml(inst.linkTarget ?? "")}</span>` : ""
            }</div>
            <div class="path-text">${escapeHtml(inst.skillMdPath)}</div>
          </div>
          <div style="display:flex;gap:5px;flex-shrink:0">
            <button class="mini-btn" data-copy-path="${escapeHtml(inst.skillMdPath)}">复制路径</button>
            <button class="mini-btn" data-open-folder="${escapeHtml(inst.archiveDir ?? inst.dirPath)}">${inst.archiveDir ? "打开包目录" : "打开"}</button>
            ${skill.deep || inst.builtin ? "" : `<button class="mini-btn danger" data-delete-install="${escapeHtml(inst.dirPath)}" title="删除此 Agent 下的安装">删除</button>`}
          </div>
        </div>
      `
      )
      .join("");

    bodyHtml = `
      <div class="paths-card">${pathsHtml}</div>
      ${renderMarkdownWithTranslationBanner(
        `local:${skill.id}:${skill.localMarkdown.length}`,
        skill.localMarkdown,
        "SKILL.md"
      )}
    `;
  }

  const topTranslateBtn = docIsEnglish
    ? `<button class="mini-btn primary" id="btn-top-doc-lang">${
        docTranslated ? (state.showOriginalDoc ? "中文" : "原文") : "翻译"
      }</button>`
    : "";

  return `
    <div class="detail-header">
      <div class="detail-title-row">
        <div class="detail-title" title="${escapeHtml(skill.slug)}">${escapeHtml(skill.name)}</div>
        ${skill.version ? `<div class="detail-slug">v${escapeHtml(skill.version)}</div>` : ""}
      </div>
      <div class="detail-summary">${renderSummaryHtml(skill)}</div>
      <div class="install-pills">
        ${projectBadge(skill, true)}
        ${compareBadge(skill)}
        ${installPills}
      </div>
    </div>

    <div class="detail-tabs">
      <div class="tab-group">
        <button class="tab-btn ${activeTab === "github" ? "active" : ""}" data-tab="github">GitHub</button>
        <button class="tab-btn ${activeTab === "local" ? "active" : ""}" data-tab="local">SKILL.md (${skill.installs.length})</button>
      </div>
      <div class="tab-actions">
        ${topTranslateBtn}
        ${activeTab === "github" ? `
          <button class="mini-btn" id="btn-toggle-bind" title="指定 GitHub 仓库">绑定仓库</button>
          <button class="quiet-btn" id="btn-refresh-gh" aria-label="刷新 GitHub" title="刷新 GitHub">${icon("refresh",14)}</button>
        ` : ""}
      </div>
    </div>

    <div class="detail-scroll" id="detail-scroll">
      ${bodyHtml}
    </div>

    <div class="reuse-bar">
      ${gh?.primary
        ? `<button class="reuse-btn" id="btn-open-gh">${icon("external")}GitHub</button>`
        : `<button class="reuse-btn" id="btn-search-gh-web">${icon("search")}GitHub</button>`}
      <div class="copy-group">
        <button class="reuse-btn" id="btn-copy-prompt" title="复制到对话中使用，不会安装 Skill">${icon("copy")}复制提示词</button>
        <details class="copy-menu">
          <summary class="reuse-btn" aria-label="更多复制选项" title="更多复制选项">${icon("down",14)}</summary>
          <div class="copy-options">
            <button id="btn-copy-md">复制 SKILL.md</button>
            ${gh?.primary ? `<button id="btn-copy-gh-url">复制仓库链接</button>
            <button id="btn-copy-install">复制安装命令</button>` : ""}
          </div>
        </details>
      </div>
      <button class="quiet-btn" id="btn-open-primary-dir" aria-label="打开目录" title="打开目录">${icon("folder",17)}</button>
      ${skill.deep || skill.installs.every(i => i.builtin) ? "" : `<button class="quiet-btn" id="btn-delete-skill" aria-label="删除 Skill" title="删除 Skill">${icon("trash",17)}</button>`}
      ${skill.installs.every(i => i.archiveDir)
        ? '<span class="doc-comparison">应用包内 · 仅预览</span>'
        : skill.deep && skill.primaryPath === skill.projectPath
        ? '<span class="doc-comparison">项目根目录 · 仅预览</span>'
        : `<button class="reuse-btn install-action" id="btn-install-agent" ${state.scanning ? "disabled" : ""}>${icon("install",16)}安装到其他 Agent</button>`}
    </div>
  `;
}

function renderSettingsModalHtml(): string {
  if (!state.showSettings) return "";
  const customDirsHtml =
    state.settings.customDirs.length === 0
      ? ""
      : state.settings.customDirs
          .map(
            (d, idx) => `
          <div class="dir-item">
            <span style="word-break:break-all">${escapeHtml(d)}</span>
            <button class="mini-btn" data-remove-dir="${idx}">移除</button>
          </div>
        `
          )
          .join("");

  return `
    <div class="modal-backdrop" id="settings-backdrop">
      <div class="modal-card">
        <div class="modal-title">
          <span>设置</span>
          <button class="quiet-btn" id="btn-close-settings" aria-label="关闭" title="关闭">${icon("close",17)}</button>
        </div>

        <div class="setting-row update-row">
          <div>
            <span id="update-current"></span>
            <button class="release-link" id="btn-release">发布记录</button>
            <button class="release-link" id="btn-recheck" hidden>重新检查</button>
            <span class="setting-sub" id="update-info" role="status"></span>
          </div>
          <button class="mini-btn primary" id="btn-settings-update">检查更新</button>
        </div>
        <label class="setting-row">
          <span>深度扫描<span class="setting-sub">后台查找项目子目录中的 SKILL.md</span></span>
          <input type="checkbox" id="chk-deep-scan" ${state.settings.deepScan !== false ? "checked" : ""} />
        </label>
        <label class="setting-row">
          <span>自动翻译英文简介与文档<span class="setting-sub">翻译时会将文本发送给翻译服务</span></span>
          <input type="checkbox" id="chk-auto-zh" ${state.settings.autoTranslateZh ? "checked" : ""} />
        </label>
        <label class="setting-row">
          悬停展开
          <input type="checkbox" id="chk-hover-expand" ${state.settings.hoverExpand ? "checked" : ""} />
        </label>
        <label class="setting-row">
          保持展开
          <input type="checkbox" id="chk-pinned" ${state.settings.pinned ? "checked" : ""} />
        </label>

        <details class="setting-fold" ${state.settings.aiApiBase ? "open" : ""}>
          <summary>自定义翻译接口</summary>
          <div class="ai-fields">
            <input id="input-ai-base" class="bind-input" placeholder="API Base URL（兼容 OpenAI）" value="${escapeHtml(state.settings.aiApiBase)}" />
            <input id="input-ai-key" class="bind-input" type="password" placeholder="API Key（仅保存在本机配置文件）" value="${escapeHtml(state.settings.aiApiKey)}" />
            <div style="display:flex;gap:6px">
              <input id="input-ai-model" class="bind-input" placeholder="模型名称" value="${escapeHtml(state.settings.aiModel)}" />
              <button class="mini-btn primary" id="btn-save-ai">保存</button>
            </div>
          </div>
        </details>

        <details class="setting-fold" ${state.settings.customDirs.length ? "open" : ""}>
          <summary>额外扫描目录</summary>
          <div style="display:flex;gap:6px">
            <input id="input-custom-dir" class="bind-input" placeholder="项目根目录或 skills 目录" />
            <button class="mini-btn primary" id="btn-add-dir">添加</button>
          </div>
          <div class="custom-dirs-list">${customDirsHtml}</div>
        </details>

        <div style="padding-top:12px;display:flex;flex-wrap:wrap;gap:8px;justify-content:space-between">
          <div style="display:flex;gap:6px">
            <button class="mini-btn" id="btn-reset-pos">胶囊居中</button>
            <button class="mini-btn" id="btn-open-cache">缓存目录</button>
          </div>
          <button class="mini-btn" id="btn-quit-app" style="color:var(--danger);border-color:rgba(248,113,113,0.35)">退出灵动岛</button>
        </div>
      </div>
    </div>
  `;
}

function updateDetailSummaryInPlace(skill: SkillEntry) {
  const summaryEl = document.querySelector<HTMLElement>("#detail-pane .detail-summary");
  if (!summaryEl) return;
  summaryEl.innerHTML = renderSummaryHtml(skill);
  bindSummaryEvents(skill);
}

function bindSummaryEvents(skill: SkillEntry) {
  document.getElementById("btn-toggle-summary-lang")?.addEventListener("click", () => {
    state.showOriginalSummary = !state.showOriginalSummary;
    updateDetailSummaryInPlace(skill);
  });
  document.getElementById("btn-translate-summary-now")?.addEventListener("click", () => {
    translateSkillSummary(skill, true);
  });
}

function renderDetailOnly(options: { resetScroll?: boolean } = {}) {
  if (!state.expanded) return;
  const pane = document.getElementById("detail-pane");
  if (!pane) {
    mountPanel(false);
    return;
  }
  const prevScrollTop = options.resetScroll
    ? 0
    : (document.getElementById("detail-scroll")?.scrollTop ?? 0);
  const filtered = getFilteredSkills();
  const selected = getSelectedSkill(filtered);
  pane.innerHTML = renderDetailHtml(selected);
  const nextScroll = document.getElementById("detail-scroll");
  if (nextScroll && prevScrollTop > 0) {
    nextScroll.scrollTop = prevScrollTop;
  }
  bindDetailEvents(selected);
}

function bindDetailEvents(selected: SkillEntry | null) {
  if (!selected) return;
  const gh = state.githubCache[selected.id];

  document.querySelectorAll<HTMLElement>("[data-tab]").forEach((el) => {
    el.addEventListener("click", () => {
      const tab = el.dataset.tab as "github" | "local";
      if (activeTabFor(selected) === tab) return;
      if (selected.projectPath) {
        state.projectGithubId = tab === "github" ? selected.id : null;
        if (tab === "github") ensureGithubLoaded(selected.id, false);
      } else {
        state.activeTab = tab;
      }
      renderDetailOnly({ resetScroll: true });
      if (!selected.projectPath && state.settings.autoTranslateZh && !state.showOriginalDoc) {
        const doc = getCurrentDocInfo(selected);
        if (doc && needsZh(doc.markdown)) {
          ensureDocTranslated(doc.key, doc.markdown, false);
        }
      }
    });
  });

  bindSummaryEvents(selected);

  const handleToggleOrTranslateDoc = () => {
    const doc = getCurrentDocInfo(selected);
    if (!doc) return;
    if (state.docZhCache[doc.key]) {
      state.showOriginalDoc = !state.showOriginalDoc;
      renderDetailOnly({ resetScroll: false });
    } else {
      state.showOriginalDoc = false;
      ensureDocTranslated(doc.key, doc.markdown, false);
    }
  };

  document.getElementById("btn-top-doc-lang")?.addEventListener("click", handleToggleOrTranslateDoc);
  document.getElementById("btn-translate-doc-now")?.addEventListener("click", () => {
    const doc = getCurrentDocInfo(selected);
    if (doc) {
      state.showOriginalDoc = false;
      ensureDocTranslated(doc.key, doc.markdown, true);
    }
  });

  document.querySelectorAll<HTMLElement>("[data-open-folder]").forEach((el) => {
    el.addEventListener("click", () => {
      const p = el.dataset.openFolder;
      if (p) openLocalFolder(p);
    });
  });

  document.querySelectorAll<HTMLElement>("[data-copy-path]").forEach((el) => {
    el.addEventListener("click", () => {
      const p = el.dataset.copyPath;
      if (p) copyText(p, "本地路径");
    });
  });

  document.querySelectorAll<HTMLElement>("[data-external-url]").forEach((el) => {
    el.addEventListener("click", (e) => {
      e.preventDefault();
      const u = el.dataset.externalUrl;
      if (u) openUrl(u);
    });
  });

  const scroll = document.getElementById("detail-scroll");
  if (scroll) {
    scroll.querySelectorAll<HTMLAnchorElement>(".md-body a[href]").forEach((a) => {
      a.addEventListener("click", (e) => {
        e.preventDefault();
        const href = a.getAttribute("href");
        if (href && (href.startsWith("https://") || href.startsWith("http://"))) {
          openUrl(href);
        }
      });
    });
  }

  document.querySelectorAll<HTMLElement>("[data-bind-candidate]").forEach((el) => {
    el.addEventListener("click", () => {
      const repo = el.dataset.bindCandidate;
      if (repo) handleBindRepo(selected.id, repo);
    });
  });

  document.getElementById("btn-toggle-bind")?.addEventListener("click", () => {
    state.showBindInput = !state.showBindInput;
    renderDetailOnly();
    const inp = document.getElementById("bind-repo-input") as HTMLInputElement | null;
    if (inp) inp.focus();
  });

  document.getElementById("btn-confirm-bind")?.addEventListener("click", () => {
    const inp = document.getElementById("bind-repo-input") as HTMLInputElement | null;
    if (inp) handleBindRepo(selected.id, inp.value);
  });

  document.getElementById("bind-repo-input")?.addEventListener("keydown", (e) => {
    if (e.key === "Enter") {
      const inp = e.target as HTMLInputElement;
      handleBindRepo(selected.id, inp.value);
    }
  });

  document.getElementById("btn-unbind")?.addEventListener("click", () => {
    handleUnbindRepo(selected.id);
  });

  document.getElementById("btn-refresh-gh")?.addEventListener("click", () => {
    ensureGithubLoaded(selected.id, true);
  });

  document.getElementById("btn-open-gh")?.addEventListener("click", () => {
    if (gh?.primary?.htmlUrl) openUrl(gh.primary.htmlUrl);
  });

  document.getElementById("btn-search-gh-web")?.addEventListener("click", () => {
    const u =
      gh?.searchUrl ??
      `https://github.com/search?q=${encodeURIComponent(selected.slug + " skill")}&type=repositories`;
    openUrl(u);
  });

  document.getElementById("btn-copy-gh-url")?.addEventListener("click", () => {
    if (gh?.primary?.htmlUrl) copyText(gh.primary.htmlUrl, " GitHub 链接");
  });

  document.getElementById("btn-copy-install")?.addEventListener("click", () => {
    copyText(buildInstallCommand(selected, gh), "安装命令");
  });

  document.getElementById("btn-copy-prompt")?.addEventListener("click", () => {
    copyText(buildCrossAgentPrompt(selected, gh), "提示词");
  });

  document.getElementById("btn-copy-md")?.addEventListener("click", () => {
    copyText(selected.localMarkdown, "本地 SKILL.md 全文");
  });

  document.getElementById("btn-open-primary-dir")?.addEventListener("click", () => {
    const primary = selected.installs.find(i => i.dirPath === selected.primaryPath);
    openLocalFolder(primary?.archiveDir ?? selected.primaryPath);
  });

  document.querySelector("#detail-pane > .reuse-bar #btn-install-agent")?.addEventListener("click", () => {
    if (updating()) return showToast("软件更新中，请稍候");
    if (state.scanning || state.deleting || state.showSettings || state.deleteModalSkillId) return;
    const sources = selected.installs.filter(i => !i.archiveDir);
    if (!sources.length) return;
    const first = sources.find(i => i.agent === state.selectedAgent) ??
      sources.find(i => state.selectedAgent === "Codex" && i.agentKey === "agents") ??
      sources.find(i => i.dirPath === selected.primaryPath) ?? sources[0];
    openInstallDialog(selected, first, escapeHtml, (report) => {
      state.report = report;
      if (!state.expanded) return renderPill();
      syncHeaderUi();
      syncFilterBar({ preserveScroll: true });
      updateListAndDetailOnly();
    });
  });

  document.getElementById("btn-delete-skill")?.addEventListener("click", () => {
    openDeleteModal(selected);
  });

  document.querySelectorAll<HTMLElement>(".paths-card [data-delete-install]").forEach((el) => {
    el.addEventListener("click", () => {
      const p = el.dataset.deleteInstall;
      if (p) openDeleteModal(selected, [p]);
    });
  });
}

function isBuiltinInstall(inst: SkillEntry["installs"][number]) {
  return inst.agentKey === "antigravity-builtin" || /[\\/]\.system[\\/]/i.test(inst.dirPath);
}

function openDeleteModal(skill: SkillEntry, presetPaths?: string[]) {
  if (updating()) return showToast("软件更新中，请稍候");
  if (skill.deep || skill.installs.every(i => i.builtin)) return;
  if (state.deleting || state.scanning || state.deleteModalSkillId || installDialogActive()) return;
  state.deleteModalSkillId = skill.id;
  state.deleteMoveToTrash = true;
  const single = skill.installs.length === 1 ? skill.installs[0] : null;
  state.deleteSelectedPaths = presetPaths ??
    (single && !skill.projectPath && !isBuiltinInstall(single) ? [single.dirPath] : []);
  syncDeleteModal();
}

function closeDeleteModal() {
  if (state.deleting) return;
  state.deleteModalSkillId = null;
  state.deleteSelectedPaths = [];
  syncDeleteModal();
}

function renderDeleteModalHtml(): string {
  if (!state.deleteModalSkillId || !state.report) return "";
  const skill = state.report.skills.find((s) => s.id === state.deleteModalSkillId);
  if (!skill) return "";

  const selectedSet = new Set(state.deleteSelectedPaths);
  const removable = skill.installs.filter(i => !i.builtin);
  const allChecked = removable.every((i) => selectedSet.has(i.dirPath));
  const selected = removable.filter((i) => selectedSet.has(i.dirPath));
  const selectedCount = selected.length;
  const onlyLinks = selectedCount > 0 && selected.every((i) => i.isLink);
  const action = onlyLinks ? "仅移除链接" : state.deleteMoveToTrash ? "确认删除" : "永久删除";
  const pathKey = (p: string) => p.startsWith("/") ? p : p.toLowerCase();
  const linkedPaths = new Set(skill.installs.flatMap(i => i.linkTarget ? [pathKey(i.linkTarget)] : []));

  const itemsHtml = removable
    .map((inst) => {
      const checked = selectedSet.has(inst.dirPath);
      const c = getAgentColor(inst.agent);
      const extraTag = [
        inst.isLink ? '<span class="ver-tag">仅移除链接</span>' : "",
        linkedPaths.has(pathKey(inst.dirPath)) ? '<span class="warn-tag">共享源目录</span>' : "",
        isBuiltinInstall(inst) ? '<span class="warn-tag">内置 Skill</span>' : "",
      ].join("");
      return `
        <label class="delete-install-item ${checked ? "checked" : ""}">
          <input type="checkbox" class="delete-path-chk" value="${escapeHtml(inst.dirPath)}" ${checked ? "checked" : ""} ${state.deleting ? "disabled" : ""} />
          <div class="delete-install-info">
            <div class="delete-install-top">
              <span class="agent-tag" style="background:${c.bg};color:${c.fg}">${escapeHtml(inst.agent)}</span>
              ${extraTag}
            </div>
            <div class="path-text">${escapeHtml(inst.dirPath)}</div>
            ${inst.linkTarget ? `<div class="path-text">→ ${escapeHtml(inst.linkTarget)}</div>` : ""}
          </div>
        </label>
      `;
    })
    .join("");

  return `
    <div class="modal-backdrop" id="delete-backdrop">
      <div class="modal-card delete-modal-card" role="dialog" aria-modal="true" aria-label="删除 Skill">
        <div class="modal-title">
          <span>${skill.projectPath ? "删除项目 Skill" : "删除 Skill"} · ${escapeHtml(skill.name)}</span>
          <button class="quiet-btn" id="btn-close-delete" aria-label="关闭" title="关闭" ${state.deleting ? "disabled" : ""}>${icon("close",17)}</button>
        </div>

        <div class="delete-sub">删除文件夹会一并移除其中的全部文件。${linkedPaths.size ? "如需保留共享源目录，请只勾选链接。" : ""}</div>

        ${
          removable.length > 1
            ? `
              <div class="delete-toolbar">
                <span style="font-size:11.5px;color:var(--text-secondary)">可删除位置 (${removable.length})</span>
                <button class="mini-btn" id="btn-delete-toggle-all" ${state.deleting ? "disabled" : ""}>${allChecked ? "取消全选" : "全选"}</button>
              </div>
            `
            : ""
        }

        <div class="delete-install-list">
          ${itemsHtml}
        </div>

        <label class="delete-trash-row">
          <input type="checkbox" id="chk-delete-trash" ${state.deleteMoveToTrash && !onlyLinks ? "checked" : ""} ${state.deleting || onlyLinks ? "disabled" : ""} />
          <div>
            <div class="setting-label">${onlyLinks ? "仅移除链接，保留源目录" : "移入回收站"}</div>
            <div class="setting-sub">${!onlyLinks && !state.deleteMoveToTrash
              ? '<strong class="delete-warning">永久删除，无法从回收站还原。</strong>'
              : ""}${skill.installs.some(i => i.isLink) ? "链接会直接移除，不进入回收站。" : ""}</div>
          </div>
        </label>

        <div class="delete-actions">
          <button class="mini-btn" id="btn-cancel-delete" ${state.deleting ? "disabled" : ""}>取消</button>
          <button class="reuse-btn danger solid" id="btn-confirm-delete" ${
            selectedCount === 0 || state.deleting ? "disabled" : ""
          }>${state.deleting ? "正在删除..." : `${action} (${selectedCount} 处)`}</button>
        </div>
      </div>
    </div>
  `;
}

function syncDeleteModal() {
  const panel = document.querySelector(".island-panel");
  if (!panel) return;
  const existing = panel.querySelector(":scope > #delete-backdrop");
  const scrollTop = existing?.querySelector(".delete-install-list")?.scrollTop ?? 0;
  const cardTop = existing?.querySelector(".delete-modal-card")?.scrollTop ?? 0;
  const focus = document.activeElement;
  const focusedIndex = Array.from(existing?.querySelectorAll("input,button") ?? []).findIndex(el => el === focus);
  existing?.remove();
  const open = Boolean(state.deleteModalSkillId && state.expanded);
  for (const child of panel.children) {
    if (child instanceof HTMLElement) child.inert = open;
  }
  if (!open) return;
  panel.insertAdjacentHTML("beforeend", renderDeleteModalHtml());
  const modal = panel.querySelector(":scope > #delete-backdrop");
  if (!modal) return;
  bindDeleteModalEvents(modal);
  const list = modal?.querySelector(".delete-install-list");
  const card = modal?.querySelector(".delete-modal-card");
  if (list) list.scrollTop = scrollTop;
  if (card) card.scrollTop = cardTop;
  modal?.querySelectorAll<HTMLElement>("input,button")[Math.max(0, focusedIndex)]?.focus({ preventScroll: true });
}

function bindDeleteModalEvents(modal: Element) {
  if (!state.deleteModalSkillId || !state.report) return;
  const skill = state.report.skills.find((s) => s.id === state.deleteModalSkillId);
  if (!skill) return;

  modal.querySelector("#btn-close-delete")?.addEventListener("click", closeDeleteModal);
  modal.querySelector("#btn-cancel-delete")?.addEventListener("click", closeDeleteModal);
  modal.addEventListener("click", (e) => {
    if (e.target === modal) {
      closeDeleteModal();
    }
  });

  modal.querySelectorAll<HTMLInputElement>(".delete-path-chk").forEach((chk) => {
    chk.addEventListener("change", () => {
      const val = chk.value;
      if (chk.checked) {
        if (!state.deleteSelectedPaths.includes(val)) {
          state.deleteSelectedPaths = [...state.deleteSelectedPaths, val];
        }
      } else {
        state.deleteSelectedPaths = state.deleteSelectedPaths.filter((p) => p !== val);
      }
      syncDeleteModal();
    });
  });

  modal.querySelector("#btn-delete-toggle-all")?.addEventListener("click", () => {
    const removable = skill.installs.filter(i => !i.builtin);
    const allSelected = removable.every((i) => state.deleteSelectedPaths.includes(i.dirPath));
    state.deleteSelectedPaths = allSelected ? [] : removable.map((i) => i.dirPath);
    syncDeleteModal();
  });

  modal.querySelector("#chk-delete-trash")?.addEventListener("change", (e) => {
    state.deleteMoveToTrash = (e.target as HTMLInputElement).checked;
    syncDeleteModal();
  });

  modal.querySelector("#btn-confirm-delete")?.addEventListener("click", () => {
    executeDeleteSkill(skill);
  });
}

async function executeDeleteSkill(skill: SkillEntry) {
  if (state.deleting || state.deleteSelectedPaths.length === 0) return;
  const targetPaths = [...state.deleteSelectedPaths];
  const prevFiltered = getFilteredSkills();
  const prevIdx = prevFiltered.findIndex((s) => s.id === skill.id);

  state.deleting = true;
  syncDeleteModal();

  try {
    const res = await invoke<DeleteSkillResult>("delete_skill_installs", {
      skillId: skill.id,
      dirPaths: targetPaths,
      moveToTrash: state.deleteMoveToTrash,
    });

    state.deleting = false;
    state.deleteModalSkillId = null;
    state.deleteSelectedPaths = [];
    syncDeleteModal();

    state.report = res.report;
    const stillExists = res.report.skills.some((s) => s.id === skill.id);
    if (!stillExists) {
      delete state.githubCache[skill.id];
    }

    reconcileFilters();

    const nextFiltered = getFilteredSkills();
    const prevSelectedId = state.selectedSkillId;
    if (!stillExists || !nextFiltered.some((s) => s.id === skill.id)) {
      if (nextFiltered.length > 0) {
        const nextIdx = prevIdx >= 0 ? Math.min(prevIdx, nextFiltered.length - 1) : 0;
        state.selectedSkillId = nextFiltered[nextIdx].id;
      } else {
        state.selectedSkillId = null;
      }
    }

    syncHeaderUi();
    syncFilterBar({ preserveScroll: true });
    updateListAndDetailOnly({
      resetListScroll: false,
      resetDetailScroll: state.selectedSkillId !== prevSelectedId,
    });

    const newlySelected = getSelectedSkill(nextFiltered);
    if (newlySelected && newlySelected.id !== prevSelectedId) {
      onSkillSelected(newlySelected);
    }

    if (!state.expanded) renderPill();
    if (res.failed.length > 0 && res.deletedPaths.length === 0) {
      showToast(`删除失败：${res.failed[0]}`);
    } else if (res.failed.length > 0) {
      showToast(`已删除 ${res.deletedPaths.length} 处，${res.failed.length} 处失败。${res.failed[0]}`);
    } else {
      const links = skill.installs.filter(i => i.isLink && res.deletedPaths.includes(i.dirPath)).length;
      const dirs = res.deletedPaths.length - links;
      const actions = [
        dirs ? `${res.movedToTrash ? "已移入回收站" : "已永久删除"} ${dirs} 个文件夹` : "",
        links ? `已移除 ${links} 个链接` : "",
      ];
      showToast(`${skill.name} · ${actions.filter(Boolean).join("，")}`);
    }
  } catch (err) {
    state.deleting = false;
    syncDeleteModal();
    showToast(`删除失败：${String(err)}`);
  }
}

function matchesAgent(skill: SkillEntry, agent: string): boolean {
  return skill.agents.includes(agent) || (agent === "Codex" && skill.agents.includes("Agents"));
}

function reconcileFilters() {
  const skills = state.report?.skills ?? [];
  if (!skills.some(scopeMatches)) state.scope = "all";
  if (!skills.some(s => scopeMatches(s) && matchesAgent(s, state.selectedAgent))) {
    state.selectedAgent = "ALL";
  }
}

function renderFilterChipsHtml(): string {
  const skills = state.report?.skills ?? [];
  const projects = skills.filter(s => s.projectPath);
  const vendorCount = projects.filter(s => s.thirdParty).length;
  const paths = [...new Set(projects.map(s => s.projectPath!))].sort();
  const visible = skills.filter(scopeMatches);
  const byAgent = new Map<string, number>();
  for (const skill of visible) {
    const names = new Set(skill.agents);
    if (names.has("Agents")) names.add("Codex");
    for (const agent of names) {
      if (agent !== "项目目录") byAgent.set(agent, (byAgent.get(agent) ?? 0) + 1);
    }
  }
  const projectMode = state.scope !== "all" && state.scope !== "global" && state.scope !== "vendor";
  const scopeBtn = (key: string, label: string, count: number, active: boolean) =>
    `<button data-scope="${key}" aria-pressed="${active}">${label} <span>${count}</span></button>`;
  return [
    `<div class="scope-switch" role="group" aria-label="Skill 来源">
       ${scopeBtn("all","全部",skills.length,state.scope === "all")}
       ${scopeBtn("global","全局",skills.length - projects.length,state.scope === "global")}
       ${scopeBtn("projects","项目",projects.length,projectMode)}
       ${vendorCount ? scopeBtn("vendor","其中第三方",vendorCount,state.scope === "vendor") : ""}
     </div>`,
    projectMode && paths.length > 1 ? `<select id="workspace-filter" aria-label="筛选项目">
      <option value="projects">所有项目</option>
      ${paths.map(p => `<option value="${escapeHtml(p)}" title="${escapeHtml(p)}" ${state.scope === p ? "selected" : ""}>${escapeHtml(paths.some(other => other !== p && projectTitle(p) === projectTitle(other)) ? p : projectTitle(p))}</option>`).join("")}
    </select>` : "",
    ...[...byAgent].sort((a,b) => b[1] - a[1]).map(([agent, count]) => {
      const c = getAgentColor(agent);
      const act = state.selectedAgent === agent ? "active" : "";
      return `
        <button class="filter-chip ${act}" data-agent="${escapeHtml(agent)}" ${agent === "Codex" ? 'title="含 Agents 共享目录，按 Skill 去重。是否加载以 Codex 为准。"' : ""}>
          <span class="chip-dot" style="background:${c.dot}"></span>
          <span>${escapeHtml(agent)} (${count})</span>
        </button>
      `;
    }),
  ].join("");
}

function bindFilterBarEvents() {
  function selectScope(scope: string) {
    const previous = state.selectedSkillId;
    state.scope = scope;
    state.selectedAgent = "ALL";
    syncFilterBar();
    document.getElementById("filter-bar")?.scrollTo(0, 0);
    updateListAndDetailOnly({ resetListScroll: true, resetDetailScroll: true });
    const next = getSelectedSkill(getFilteredSkills());
    if (next && next.id !== previous) onSkillSelected(next);
  }
  document.querySelectorAll<HTMLElement>(".filter-bar [data-scope]").forEach(el => {
    el.onclick = () => selectScope(el.dataset.scope!);
  });
  const workspace = document.querySelector<HTMLSelectElement>("#workspace-filter");
  if (workspace) workspace.onchange = () => selectScope(workspace.value);
  document.querySelectorAll<HTMLElement>(".filter-bar [data-agent]").forEach((el) => {
    el.addEventListener("click", () => {
      const nextAgent = state.selectedAgent === el.dataset.agent ? "ALL" : el.dataset.agent!;
      state.selectedAgent = nextAgent;
      document.querySelectorAll<HTMLElement>(".filter-bar [data-agent]").forEach((chip) => {
        chip.classList.toggle("active", (chip.dataset.agent ?? "ALL") === nextAgent);
      });
      const prevSelectedId = state.selectedSkillId;
      updateListAndDetailOnly({ resetListScroll: true, resetDetailScroll: true });
      const filtered = getFilteredSkills();
      const sel = getSelectedSkill(filtered);
      if (sel && sel.id !== prevSelectedId) {
        onSkillSelected(sel);
      }
    });
  });
}

function syncFilterBar(options: { preserveScroll?: boolean } = {}) {
  const bar = document.getElementById("filter-bar");
  if (!bar) return;
  const prevScrollLeft = options.preserveScroll ? bar.scrollLeft : 0;
  bar.innerHTML = renderFilterChipsHtml();
  if (prevScrollLeft > 0) {
    bar.scrollLeft = prevScrollLeft;
  }
  bindFilterBarEvents();
}

function syncHeaderUi() {
  const totalUnique = state.report?.totalUnique ?? 0;
  const totalInstalls = state.report?.totalInstalls ?? 0;
  const metaEl = document.getElementById("brand-meta");
  if (metaEl) {
    metaEl.textContent = `${totalUnique} 项 · ${totalInstalls} 处`;
  }
  const clearBtn = document.getElementById("btn-clear-search");
  if (clearBtn) {
    clearBtn.hidden = !state.searchQuery;
  }
  const pinBtn = document.getElementById("btn-pin");
  if (pinBtn) {
    pinBtn.classList.toggle("active", state.settings.pinned);
    pinBtn.title = state.settings.pinned ? "已钉住（点击取消）" : "钉住面板防止点击外部收起";
  }
  const rescanBtn = document.getElementById("btn-rescan");
  const installBtn = document.querySelector<HTMLButtonElement>("#btn-install-agent");
  if (installBtn) installBtn.disabled = state.scanning;
  if (rescanBtn) {
    rescanBtn.classList.toggle("spinning", state.scanning);
    rescanBtn.title = state.scanning ? "正在扫描…" : state.settings.deepScan !== false ? "重新扫描（含深度扫描）" : "重新扫描";
  }
  const settingsBtn = document.getElementById("btn-settings");
  if (settingsBtn) {
    settingsBtn.classList.toggle("active", state.showSettings);
  }
  updateTranslateHeaderBtn();
}

function syncSettingsModal() {
  const existing = document.getElementById("settings-backdrop");
  if (existing) existing.remove();
  if (!state.showSettings || !state.expanded) return;
  const panel = document.querySelector(".island-panel");
  if (!panel) return;
  panel.insertAdjacentHTML("beforeend", renderSettingsModalHtml());
  renderUpdate();
  bindSettingsEvents();
}

function mountPanel(playEnterAnim = false) {
  const filtered = getFilteredSkills();
  const selected = getSelectedSkill(filtered);
  if (selected && state.selectedSkillId !== selected.id) {
    state.selectedSkillId = selected.id;
  }

  const totalUnique = state.report?.totalUnique ?? 0;
  const totalInstalls = state.report?.totalInstalls ?? 0;
  const untranslatedCount = countUntranslatedSkills();

  const batchLabel = state.batchTranslating
    ? `译 ${state.batchDone}/${state.batchTotal}`
    : `翻译 (${untranslatedCount})`;

  rootEl.innerHTML = `
    <div class="island-panel ${playEnterAnim ? "panel-enter" : ""}">
      <div class="panel-header">
        <div class="brand-group">
          <span class="pulse-dot"></span>
          <span class="brand-title">Skill 灵动岛</span>
          <span class="brand-meta" id="brand-meta">${totalUnique} 项 · ${totalInstalls} 处</span>
        </div>

        <div class="search-wrap">
          <span class="search-icon">${icon("search",14)}</span>
          <input id="search-input" class="search-input" placeholder="搜索 Skill、项目或 Agent" aria-label="搜索 Skill、用途、项目、Agent 或 GitHub" value="${escapeHtml(state.searchQuery)}" />
          <button class="search-clear" id="btn-clear-search" ${state.searchQuery ? "" : "hidden"}>×</button>
        </div>

        <div class="header-actions">
          <button class="icon-btn" id="btn-update" hidden></button>
          <button class="icon-btn ${state.batchTranslating ? "active" : ""}" id="btn-batch-translate" ${!state.batchTranslating && !untranslatedCount ? "hidden" : ""} title="${
            untranslatedCount > 0 ? `一键翻译剩余 ${untranslatedCount} 个英文 Skill 简介并永久缓存` : "全部英文简介均已缓存中文"
          }">${batchLabel}</button>
          <button class="icon-btn ${state.settings.pinned ? "active" : ""}" id="btn-pin" title="${
            state.settings.pinned ? "已钉住（点击取消）" : "钉住面板防止点击外部收起"
          }" aria-label="钉住面板">${icon("pin",16)}</button>
          <button class="icon-btn ${state.scanning ? "spinning" : ""}" id="btn-rescan" title="重新扫描本机 Skills">
            ${icon("refresh")}
          </button>
          <button class="icon-btn ${state.showSettings ? "active" : ""}" id="btn-settings" title="设置" aria-label="设置">${icon("sliders",16)}</button>
          <button class="icon-btn" id="btn-collapse" title="收起 (Esc)" aria-label="收起">${icon("minus",16)}</button>
        </div>
      </div>

      <div class="filter-bar" id="filter-bar">${renderFilterChipsHtml()}</div>

      <div class="panel-body">
        <div class="skill-list" id="skill-list">
          ${renderSkillListHtml(filtered, selected?.id ?? null)}
        </div>
        <div class="detail-pane" id="detail-pane">
          ${renderDetailHtml(selected)}
        </div>
      </div>

      ${renderSettingsModalHtml()}
      ${state.toastText ? `<div class="toast">${escapeHtml(state.toastText)}</div>` : ""}
    </div>
  `;

  renderUpdate();
  if (playEnterAnim) {
    const panelEl = rootEl.querySelector<HTMLElement>(".island-panel");
    panelEl?.addEventListener(
      "animationend",
      () => {
        panelEl.classList.remove("panel-enter");
      },
      { once: true }
    );
  }

  const searchInput = document.getElementById("search-input") as HTMLInputElement | null;
  if (searchInput) {
    searchInput.addEventListener("input", () => {
      state.searchQuery = searchInput.value;
      syncHeaderUi();
      const prevSelectedId = state.selectedSkillId;
      updateListAndDetailOnly({ resetListScroll: true, resetDetailScroll: false });
      const filteredNow = getFilteredSkills();
      const selNow = getSelectedSkill(filteredNow);
      if (selNow && selNow.id !== prevSelectedId) {
        onSkillSelected(selNow);
      }
    });
  }

  document.getElementById("btn-clear-search")?.addEventListener("click", () => {
    state.searchQuery = "";
    const inp = document.getElementById("search-input") as HTMLInputElement | null;
    if (inp) {
      inp.value = "";
      inp.focus();
    }
    syncHeaderUi();
    const prevSelectedId = state.selectedSkillId;
    updateListAndDetailOnly({ resetListScroll: true, resetDetailScroll: false });
    const filteredNow = getFilteredSkills();
    const selNow = getSelectedSkill(filteredNow);
    if (selNow && selNow.id !== prevSelectedId) {
      onSkillSelected(selNow);
    }
  });

  document.getElementById("btn-batch-translate")?.addEventListener("click", () => {
    startBatchTranslateAll();
  });

  bindFilterBarEvents();

  document.getElementById("btn-pin")?.addEventListener("click", async () => {
    state.settings.pinned = !state.settings.pinned;
    await invoke("save_settings", { settings: state.settings });
    showToast(state.settings.pinned ? "已钉住面板，失焦不自动收起" : "已取消钉住");
    syncHeaderUi();
    const chk = document.getElementById("chk-pinned") as HTMLInputElement | null;
    if (chk) chk.checked = state.settings.pinned;
  });

  document.getElementById("btn-rescan")?.addEventListener("click", () => {
    runScan(true);
  });

  document.getElementById("btn-settings")?.addEventListener("click", () => {
    state.showSettings = !state.showSettings;
    syncHeaderUi();
    syncSettingsModal();
  });

  document.getElementById("btn-collapse")?.addEventListener("click", () => {
    setExpanded(false);
  });

  bindListCardEvents();
  bindDetailEvents(selected);
  bindSettingsEvents();
}

function updateSelectedCardHighlight(prevId: string | null, nextId: string | null) {
  if (prevId && prevId !== nextId) {
    const prevEl = document.querySelector<HTMLElement>(
      `#skill-list [data-skill-id="${CSS.escape(prevId)}"]`
    );
    prevEl?.classList.remove("selected");
  }
  if (nextId) {
    const nextEl = document.querySelector<HTMLElement>(
      `#skill-list [data-skill-id="${CSS.escape(nextId)}"]`
    );
    nextEl?.classList.add("selected");
  }
}

function selectSkillInList(skill: SkillEntry) {
  const prevId = state.selectedSkillId;
  if (prevId === skill.id) return;
  state.selectedSkillId = skill.id;
  state.showBindInput = false;
  state.showOriginalSummary = false;
  state.showOriginalDoc = false;
  updateSelectedCardHighlight(prevId, skill.id);
  renderDetailOnly({ resetScroll: true });
  onSkillSelected(skill);
}

function bindListCardEvents() {
  document.querySelectorAll<HTMLElement>("#skill-list [data-skill-id]").forEach((el) => {
    el.addEventListener("click", () => {
      const id = el.dataset.skillId;
      if (!id) return;
      const skill = state.report?.skills.find((s) => s.id === id);
      if (!skill) return;
      selectSkillInList(skill);
    });
  });
}

function updateListAndDetailOnly(
  options: { resetListScroll?: boolean; resetDetailScroll?: boolean } = {}
) {
  const filtered = getFilteredSkills();
  const selected = getSelectedSkill(filtered);
  if (selected) {
    state.selectedSkillId = selected.id;
  }
  const listEl = document.getElementById("skill-list");
  if (listEl) {
    const prevListScrollTop = options.resetListScroll ? 0 : listEl.scrollTop;
    listEl.innerHTML = renderSkillListHtml(filtered, selected?.id ?? null);
    if (prevListScrollTop > 0) {
      listEl.scrollTop = prevListScrollTop;
    }
    bindListCardEvents();
  }
  renderDetailOnly({ resetScroll: Boolean(options.resetDetailScroll) });
}

function bindSettingsEvents() {
  if (!state.showSettings) return;
  document.getElementById("btn-close-settings")?.addEventListener("click", () => {
    state.showSettings = false;
    syncHeaderUi();
    syncSettingsModal();
  });
  document.getElementById("settings-backdrop")?.addEventListener("click", (e) => {
    if ((e.target as HTMLElement).id === "settings-backdrop") {
      state.showSettings = false;
      syncHeaderUi();
      syncSettingsModal();
    }
  });

  document.getElementById("chk-deep-scan")?.addEventListener("change", async (e) => {
    const enabled = (e.target as HTMLInputElement).checked;
    state.settings.deepScan = enabled;
    try {
      await invoke("save_settings", { settings: state.settings });
      await runScan(true);
    } catch (error) {
      state.settings.deepScan = !enabled;
      syncSettingsModal();
      showToast(`保存扫描设置失败：${String(error)}`);
    }
  });

  document.getElementById("chk-auto-zh")?.addEventListener("change", async (e) => {
    state.settings.autoTranslateZh = (e.target as HTMLInputElement).checked;
    await invoke("save_settings", { settings: state.settings });
    showToast(state.settings.autoTranslateZh ? "已开启自动中文翻译" : "已关闭自动翻译");
    if (state.settings.autoTranslateZh) {
      const sel = getSelectedSkill(getFilteredSkills());
      if (sel) triggerAutoTranslateForCurrentSkill(sel);
      autoTranslateInitialBatch();
    }
  });

  document.getElementById("chk-hover-expand")?.addEventListener("change", async (e) => {
    state.settings.hoverExpand = (e.target as HTMLInputElement).checked;
    await invoke("save_settings", { settings: state.settings });
    showToast(state.settings.hoverExpand ? "已开启悬停自动展开" : "已关闭悬停自动展开");
  });

  document.getElementById("chk-pinned")?.addEventListener("change", async (e) => {
    state.settings.pinned = (e.target as HTMLInputElement).checked;
    await invoke("save_settings", { settings: state.settings });
    syncHeaderUi();
  });

  document.getElementById("btn-save-ai")?.addEventListener("click", async () => {
    const base = (document.getElementById("input-ai-base") as HTMLInputElement | null)?.value.trim() ?? "";
    const key = (document.getElementById("input-ai-key") as HTMLInputElement | null)?.value.trim() ?? "";
    const model = (document.getElementById("input-ai-model") as HTMLInputElement | null)?.value.trim() ?? "";
    state.settings.aiApiBase = base;
    state.settings.aiApiKey = key;
    state.settings.aiModel = model;
    await invoke("save_settings", { settings: state.settings });
    showToast(base && key ? "已保存自定义 AI 翻译接口" : "已清空自定义接口，使用内置免费翻译");
  });

  document.getElementById("btn-add-dir")?.addEventListener("click", async () => {
    const inp = document.getElementById("input-custom-dir") as HTMLInputElement | null;
    const val = inp?.value.trim() ?? "";
    if (!val) return;
    if (!state.settings.customDirs.includes(val)) {
      state.settings.customDirs = [...state.settings.customDirs, val];
      await invoke("save_settings", { settings: state.settings });
      await runScan(true);
    }
  });

  document.querySelectorAll<HTMLElement>("[data-remove-dir]").forEach((btn) => {
    btn.addEventListener("click", async () => {
      const idx = Number(btn.dataset.removeDir);
      state.settings.customDirs = state.settings.customDirs.filter((_, i) => i !== idx);
      await invoke("save_settings", { settings: state.settings });
      await runScan(true);
    });
  });

  document.getElementById("btn-reset-pos")?.addEventListener("click", async () => {
    await invoke("reset_pill_position");
    state.settings.pillX = null;
    showToast("灵动岛已恢复顶部居中");
  });

  document.getElementById("btn-open-cache")?.addEventListener("click", () => {
    invoke("open_cache_dir").catch((e) => showToast(String(e)));
  });

  document.getElementById("btn-quit-app")?.addEventListener("click", () => {
    invoke("quit_app");
  });
}

async function init() {
  startUpdates(showToast, () => state.deleting || !!state.deleteModalSkillId || installDialogActive() || installing());
  await loadSettings();
  renderPill();

  await listen<boolean>("island:state", (event) => {
    applyExpandedView(event.payload);
  });

  await listen("island:rescan", () => {
    runScan(true);
  });
  if (state.settings.deepScan !== false) {
    void runScan(false, true).then(() => {
      if (state.settings.deepScan !== false && !state.scanning) void runScan();
    });
  } else {
    void runScan();
  }

  const openCopyMenu = () => document.querySelector<HTMLDetailsElement>(".reuse-bar .copy-menu[open]");
  document.addEventListener("click", (e) => {
    const menu = openCopyMenu();
    if (menu && !menu.querySelector("summary")?.contains(e.target as Node)) menu.open = false;
  });
  document.addEventListener("focusin", (e) => {
    const menu = openCopyMenu();
    if (menu && !menu.contains(e.target as Node)) menu.open = false;
  });
  window.addEventListener("keydown", (e) => {
    if (!state.expanded || installDialogActive()) return;
    const menu = openCopyMenu();
    if (menu) {
      if (e.key === "Escape") {
        menu.open = false;
        menu.querySelector("summary")?.focus();
      }
      return;
    }
    if (e.key === "Escape") {
      if (state.deleteModalSkillId) {
        closeDeleteModal();
      } else if (state.showSettings) {
        state.showSettings = false;
        syncHeaderUi();
        syncSettingsModal();
      } else if (state.showBindInput) {
        state.showBindInput = false;
        renderDetailOnly({ resetScroll: false });
      } else {
        setExpanded(false);
      }
      return;
    }
    if (state.deleteModalSkillId || state.showSettings) return;
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      const activeTag = document.activeElement?.tagName;
      if (activeTag === "SELECT") return;
      if (activeTag === "INPUT" && (document.activeElement as HTMLInputElement).id !== "search-input") {
        return;
      }
      const filtered = getFilteredSkills();
      if (filtered.length === 0) return;
      e.preventDefault();
      const curIdx = filtered.findIndex((s) => s.id === state.selectedSkillId);
      const nextIdx =
        e.key === "ArrowDown"
          ? (curIdx + 1) % filtered.length
          : (curIdx - 1 + filtered.length) % filtered.length;
      const next = filtered[nextIdx];
      selectSkillInList(next);
      const card = document.querySelector(`#skill-list [data-skill-id="${CSS.escape(next.id)}"]`);
      card?.scrollIntoView({ block: "nearest" });
    }
  });
}

init();
