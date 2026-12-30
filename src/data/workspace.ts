export type ProjectAppType = "web_app" | "github_repo" | "local_path";

export interface ProjectRecord {
  id: number;
  name: string;
  description: string;
  status: "Active" | "Paused" | "Completed";
  app_type: ProjectAppType;
  source_value: string;
  created_at: string;
  updated_at: string;
}

export interface TargetRecord {
  id: string;
  name: string;
  target_type: "Web Application" | "API" | "Network" | "Host";
  project: string;
  status: "Active" | "Paused" | "Inactive";
  last_scanned: string;
  created_at: string;
}

export interface FindingRecord {
  id: string;
  title: string;
  severity: "Critical" | "High" | "Medium" | "Low" | "Info";
  status: "Open" | "In Progress" | "Resolved" | "Accepted" | "False Positive";
  target: string;
  project: string;
  scan_id: string;
  description: string;
  evidence: string;
  impact: string;
  remediation: string;
  discovered_at: string;
  updated_at: string;
  cve_ids: string;
  cwe_ids: string;
}

export interface KevInfo {
  vendor_project: string;
  product: string;
  date_added: string;
  known_ransomware: string;
}

export interface MappedMitigation {
  mitigation_id: string;
  name: string;
  description: string;
}

export interface MappedTechnique {
  technique_id: string;
  name: string;
  tactic: string;
  description: string;
  mitigations: MappedMitigation[];
}

export interface MappedCapec {
  capec_id: string;
  name: string;
  description: string;
  matched_cwes: string[];
  attack_technique_ids: string[];
}

export interface CveMappingResult {
  cve_id: string;
  description: string;
  cvss_score: number | null;
  published: string;
  last_modified: string;
  cwe_ids: string[];
  kev: KevInfo | null;
  epss_score?: number | null;
  epss_percentile?: number | null;
  epss_date?: string | null;
  capec_entries: MappedCapec[];
  techniques: MappedTechnique[];
}

export interface ScanAnalysisResult {
  extracted_cve_ids: string[];
  extracted_cwe_ids: string[];
  mapped_cves: CveMappingResult[];
  unmapped_cve_ids: string[];
  kev_matches: string[];
}

export function cvssToSeverity(
  score: number | null,
): FindingRecord["severity"] {
  if (score === null) return "Medium";
  if (score >= 9.0) return "Critical";
  if (score >= 7.0) return "High";
  if (score >= 4.0) return "Medium";
  if (score > 0) return "Low";
  return "Info";
}

export function formatMitigationsText(result: CveMappingResult): string {
  const seen = new Set<string>();
  const lines: string[] = [];
  for (const tech of result.techniques) {
    for (const mit of tech.mitigations) {
      if (seen.has(mit.mitigation_id)) continue;
      seen.add(mit.mitigation_id);
      lines.push(`${mit.mitigation_id} — ${mit.name}: ${mit.description}`);
    }
  }
  return lines.join("\n\n");
}

export interface BackendScanResult {
  scan_id: string;
  name: string;
  target: string;
  target_type: string;
  project: string;
  tool_id: string;
  status: string;
  stdout: string;
  stderr: string;
  exit_code: number | null;
}

export interface BatchToolResult {
  tool_id: string;
  scan_id: string | null;
  status: string;
  exit_code: number | null;
  error: string | null;
  cve_ids: string[];
  kev_matches: string[];
}

export interface BatchScanSummary {
  target: string;
  project: string;
  results: BatchToolResult[];
  extracted_cve_ids: string[];
  kev_matches: string[];
}

export interface BatchScanProgress {
  tool_id: string;
  status: string;
  completed: number;
  total: number;
}

export interface ImageAttachment {
  mime_type: string;
  base64_data: string;
}

export interface ReportRecord {
  id: string;
  name: string;
  project: string;
  format: "html" | "md" | "tex";
  file_path: string;
  findings_count: number;
  critical_count: number;
  status: string;
  created_at: string;
}

export interface SeverityCount {
  severity: string;
  findings: number;
  color: string;
}

export interface DashboardActionItem {
  id: string;
  kind: "critical" | "high" | "scan";
  title: string;
  description: string;
  route: string;
}

export interface DashboardSummary {
  projects_count: number;
  targets_count: number;
  active_scans_count: number;
  findings_count: number;
  critical_count: number;
  cve_db_count: number;
  attack_techniques_count: number;
  severity_counts: SeverityCount[];
  action_items: DashboardActionItem[];
  active_scans: BackendScanResult[];
}

export interface CustomToolRecord {
  id: string;
  name: string;
  description: string;
  category: string;
  command: string;
  target_strategy: "append" | "flag";
  target_flag: string;
  created_at: string;
}

export interface LocalModelInfo {
  name: string;
  size_bytes: number | null;
  modified_at: string | null;
}

export interface SourceSyncStatus {
  source: string;
  label: string;
  last_synced: string | null;
  row_count: number;
}

export interface AppSettings {
  nvd_api_key: string;
  llm_provider: "local" | "cloud";
  ollama_url: string;
  ollama_model: string;
  cloud_api_url: string;
  cloud_api_key: string;
  cloud_model: string;
  workspace_dir: string;
}

export interface VerificationProposal {
  proposal_id: string;
  tool_id: string;
  title: string;
  rationale: string;
  target: string;
  args: string[];
  non_destructive: boolean;
  installed: boolean;
}

export interface VerificationOutcome {
  proposal_id: string;
  tool_id: string;
  args: string[];
  stdout: string;
  stderr: string;
  exit_code: number | null;
  summary: string;
}

export interface StaticFindingCandidate {
  rule_id: string;
  title: string;
  severity: string;
  cwe_id: string;
  file: string;
  line: number;
  snippet: string;
}

export interface CandidateJustification {
  is_likely_valid: boolean;
  reasoning: string;
  quoted_evidence: string;
}

export interface ProjectContextSummary {
  root: string;
  files: Array<{
    path: string;
    relative_path: string;
    extension: string | null;
    size: number;
  }>;
  languages: string[];
  frameworks: string[];
  manifests: string[];
  security_relevant_files: string[];
}

export interface OsvMatch {
  dependency: {
    ecosystem: string;
    name: string;
    version: string;
  };
  osv_id: string;
  summary: string;
  severity: string;
  related_cve_ids: string[];
}

export interface CodeAnalysisReport {
  source: string;
  context: ProjectContextSummary;
  candidates: StaticFindingCandidate[];
  dependency_matches: OsvMatch[];
}

export function formatBytes(bytes: number | null): string {
  if (!bytes || bytes <= 0) return "";
  const gb = bytes / (1024 * 1024 * 1024);
  if (gb >= 1) return `${gb.toFixed(1)} GB`;
  const mb = bytes / (1024 * 1024);
  return `${mb.toFixed(0)} MB`;
}

export function formatShortDate(value: string): string {
  if (!value || value === "Never" || value === "Just now") {
    return value || "—";
  }
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) {
    return value;
  }
  return date.toLocaleString(undefined, {
    month: "short",
    day: "numeric",
    year: "numeric",
    hour: "2-digit",
    minute: "2-digit",
  });
}
