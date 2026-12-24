export interface SkillInstall {
  builtin: boolean;
  archiveDir: string | null;
  agent: string;
  agentKey: string;
  rootDir: string;
  dirPath: string;
  skillMdPath: string;
  version: string | null;
  isLink: boolean;
  linkTarget: string | null;
}

export interface SkillEntry {
  id: string;
  projectPath: string | null;
  deep: boolean;
  thirdParty: boolean;
  comparison: string | null;
  slug: string;
  name: string;
  description: string;
  descriptionZh: string | null;
  needsTranslation: boolean;
  version: string | null;
  agents: string[];
  installs: SkillInstall[];
  primaryPath: string;
  primarySkillMd: string;
  localMarkdown: string;
  explicitGithubRepos: string[];
  cachedGithubRepo: string | null;
  cachedGithubStars: number | null;
  hasManualBinding: boolean;
}

export interface AgentStat {
  agent: string;
  count: number;
  rootDirs: string[];
}

export interface ScanReport {
  deepLimited: boolean;
  skills: SkillEntry[];
  totalUnique: number;
  totalInstalls: number;
  agentStats: AgentStat[];
  scannedRoots: string[];
  scannedAt: number;
}

export interface DeleteSkillResult {
  skillId: string;
  deletedPaths: string[];
  failed: string[];
  movedToTrash: boolean;
  report: ScanReport;
}

export interface GithubRepoSummary {
  fullName: string;
  htmlUrl: string;
  description: string | null;
  stars: number;
  forks: number;
  language: string | null;
  topics: string[];
  defaultBranch: string;
  updatedAt: string | null;
  license: string | null;
  matchReason: string;
  score: number;
}

export interface GithubLookupResult {
  skillId: string;
  status: "found" | "not_found" | "rate_limited" | "offline" | string;
  message: string | null;
  source: "manual" | "explicit" | "search" | "none" | string;
  primary: GithubRepoSummary | null;
  readmeMarkdown: string | null;
  readmeSource: string | null;
  candidates: GithubRepoSummary[];
  searchUrl: string;
  fetchedAt: number;
  fromCache: boolean;
  usedGhAuth: boolean;
}

export interface AppSettings {
  deepScan: boolean;
  customDirs: string[];
  hoverExpand: boolean;
  pinned: boolean;
  pillX: number | null;
  hotkey: string;
  autoTranslateZh: boolean;
  aiApiBase: string;
  aiApiKey: string;
  aiModel: string;
}
