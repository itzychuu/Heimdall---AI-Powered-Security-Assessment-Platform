import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { Link, useNavigate, useParams } from "react-router-dom";

import type { ProjectStatus } from "../data/projects";
import type { TargetType } from "../types/target";
import {
  formatShortDate,
  type BackendScanResult,
  type BatchScanProgress,
  type BatchScanSummary,
  type CandidateJustification,
  type CodeAnalysisReport,
  type FindingRecord,
  type OsvMatch,
  type ProjectAppType,
  type ProjectRecord,
  type ReportRecord,
  type StaticFindingCandidate,
  type TargetRecord,
} from "../data/workspace";

const APP_TYPE_LABELS: Record<ProjectAppType, string> = {
  web_app: "Web App",
  github_repo: "GitHub Repo",
  local_path: "Local Codebase",
};

interface DetectedToolInfo {
  tool_id: string;
  installed: boolean;
}

const TARGET_TYPES: TargetType[] = [
  "Web Application",
  "API",
  "Network",
  "Host",
];

type ProjectTab =
  | "Overview"
  | "Targets"
  | "Scans"
  | "Findings"
  | "Reports"
  | "Settings";

const TABS: ProjectTab[] = [
  "Overview",
  "Targets",
  "Scans",
  "Findings",
  "Reports",
  "Settings",
];

export default function ProjectDetails() {
  const { projectId } = useParams();
  const navigate = useNavigate();

  const [project, setProject] = useState<ProjectRecord | null>(null);
  const [targets, setTargets] = useState<TargetRecord[]>([]);
  const [scans, setScans] = useState<BackendScanResult[]>([]);
  const [findings, setFindings] = useState<FindingRecord[]>([]);
  const [reports, setReports] = useState<ReportRecord[]>([]);
  const [loading, setLoading] = useState(true);
  const [activeTab, setActiveTab] = useState<ProjectTab>("Overview");

  const [isAddTargetOpen, setIsAddTargetOpen] = useState(false);
  const [newTargetName, setNewTargetName] = useState("");
  const [newTargetType, setNewTargetType] =
    useState<TargetType>("Web Application");
  const [addingTarget, setAddingTarget] = useState(false);
  const [targetError, setTargetError] = useState("");

  const [isAnalyzeOpen, setIsAnalyzeOpen] = useState(false);
  const [analyzeMode, setAnalyzeMode] = useState<"path" | "git">("path");
  const [analyzeInput, setAnalyzeInput] = useState("");
  const [analyzingCode, setAnalyzingCode] = useState(false);
  const [analyzeError, setAnalyzeError] = useState("");
  const [analysisReport, setAnalysisReport] =
    useState<CodeAnalysisReport | null>(null);
  const [savedCandidateKeys, setSavedCandidateKeys] = useState<
    Record<string, boolean>
  >({});
  const [verifyingKey, setVerifyingKey] = useState<string | null>(null);
  const [justifications, setJustifications] = useState<
    Record<string, CandidateJustification>
  >({});
  const [justifyErrors, setJustifyErrors] = useState<Record<string, string>>({});

  const [reportError, setReportError] = useState("");

  const [isBatchOpen, setIsBatchOpen] = useState(false);
  const [batchTarget, setBatchTarget] = useState("");
  const [availableTools, setAvailableTools] = useState<DetectedToolInfo[]>([]);
  const [selectedToolIds, setSelectedToolIds] = useState<string[]>([]);
  const [batchRunning, setBatchRunning] = useState(false);
  const [batchProgress, setBatchProgress] = useState<
    Record<string, BatchScanProgress>
  >({});
  const [batchSummary, setBatchSummary] = useState<BatchScanSummary | null>(
    null,
  );
  const [batchError, setBatchError] = useState("");

  const [editName, setEditName] = useState("");
  const [editDescription, setEditDescription] = useState("");
  const [editStatus, setEditStatus] = useState<ProjectStatus>("Active");
  const [saving, setSaving] = useState(false);
  const [settingsMsg, setSettingsMsg] = useState("");
  const [settingsError, setSettingsError] = useState("");

  useEffect(() => {
    const id = Number(projectId);
    if (!projectId || Number.isNaN(id)) {
      setProject(null);
      setLoading(false);
      return;
    }

    let cancelled = false;
    async function load() {
      try {
        setLoading(true);
        const [proj, allTargets, allScans, allFindings, allReports] =
          await Promise.all([
            invoke<ProjectRecord | null>("get_project", { id }),
            invoke<TargetRecord[]>("list_targets"),
            invoke<BackendScanResult[]>("list_scans"),
            invoke<FindingRecord[]>("list_findings"),
            invoke<ReportRecord[]>("list_reports").catch(() => [] as ReportRecord[]),
          ]);
        if (cancelled) return;
        setProject(proj);
        if (proj) {
          setEditName(proj.name);
          setEditDescription(proj.description);
          setEditStatus(proj.status);
          setTargets(allTargets.filter((t) => t.project === proj.name));
          setScans(allScans.filter((s) => s.project === proj.name));
          setFindings(allFindings.filter((f) => f.project === proj.name));
          setReports(
            allReports.filter(
              (r) => r.project === proj.name || r.project === "All Projects",
            ),
          );
        }
      } catch (err) {
        if (!cancelled) {
          setSettingsError(String(err));
          setProject(null);
        }
      } finally {
        if (!cancelled) setLoading(false);
      }
    }

    load();
    return () => {
      cancelled = true;
    };
  }, [projectId]);

  async function handleSaveSettings(event: React.FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!project) return;
    if (!editName.trim()) {
      setSettingsError("Project name cannot be empty.");
      return;
    }

    setSaving(true);
    setSettingsMsg("");
    setSettingsError("");
    try {
      const updated = await invoke<ProjectRecord>("save_project", {
        project: {
          ...project,
          name: editName.trim(),
          description: editDescription.trim(),
          status: editStatus,
        },
      });
      setProject(updated);
      setSettingsMsg("Project updated.");
    } catch (err) {
      setSettingsError(String(err));
    } finally {
      setSaving(false);
    }
  }

  async function handleAddTarget(event: React.FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!project) return;
    const trimmed = newTargetName.trim();
    if (!trimmed) {
      setTargetError("Target address is required.");
      return;
    }
    setAddingTarget(true);
    setTargetError("");
    try {
      const saved = await invoke<TargetRecord>("save_target", {
        target: {
          id: "",
          name: trimmed,
          target_type: newTargetType,
          project: project.name,
          status: "Active",
          last_scanned: "Never",
        },
      });
      setTargets((current) => [saved, ...current]);
      setNewTargetName("");
      setIsAddTargetOpen(false);
    } catch (err) {
      setTargetError(String(err));
    } finally {
      setAddingTarget(false);
    }
  }

  async function handleDeleteTarget(target: TargetRecord) {
    if (!window.confirm(`Delete target "${target.name}"?`)) return;
    try {
      await invoke<boolean>("delete_target", { id: target.id });
      setTargets((current) => current.filter((item) => item.id !== target.id));
    } catch (err) {
      setTargetError(String(err));
    }
  }

  async function handleAnalyzeCode(event: React.FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const trimmed = analyzeInput.trim();
    if (!trimmed) {
      setAnalyzeError(
        analyzeMode === "git"
          ? "Enter a Git repository URL."
          : "Enter a local directory path.",
      );
      return;
    }
    setAnalyzingCode(true);
    setAnalyzeError("");
    setAnalysisReport(null);
    setSavedCandidateKeys({});
    try {
      const report =
        analyzeMode === "git"
          ? await invoke<CodeAnalysisReport>("analyze_git_repo", {
              url: trimmed,
            })
          : await invoke<CodeAnalysisReport>("analyze_codebase", {
              path: trimmed,
            });
      setAnalysisReport(report);
    } catch (err) {
      setAnalyzeError(String(err));
    } finally {
      setAnalyzingCode(false);
    }
  }

  async function handleVerifyCandidate(cand: StaticFindingCandidate) {
    const key = `${cand.rule_id}-${cand.file}-${cand.line}`;
    setVerifyingKey(key);
    setJustifyErrors((prev) => {
      const next = { ...prev };
      delete next[key];
      return next;
    });
    try {
      const res = await invoke<CandidateJustification>(
        "justify_static_candidate",
        {
          candidate: cand,
          surroundingContext: cand.snippet,
        },
      );
      setJustifications((prev) => ({ ...prev, [key]: res }));
    } catch (err) {
      setJustifyErrors((prev) => ({ ...prev, [key]: String(err) }));
    } finally {
      setVerifyingKey(null);
    }
  }

  async function handleSaveOsvMatch(matchItem: OsvMatch) {
    if (!project) return;
    const key = `osv-${matchItem.osv_id}-${matchItem.dependency.name}`;
    try {
      const saved = await invoke<FindingRecord>("save_finding", {
        finding: {
          id: "",
          title: `${matchItem.dependency.name}@${matchItem.dependency.version} (${matchItem.osv_id})`,
          severity: "High",
          status: "Open",
          target: analysisReport?.source ?? analyzeInput.trim(),
          project: project.name,
          scan_id: "",
          description:
            matchItem.summary ||
            `Vulnerable ${matchItem.dependency.ecosystem} dependency ${matchItem.dependency.name} ${matchItem.dependency.version}.`,
          evidence: `${matchItem.dependency.ecosystem}: ${matchItem.dependency.name}@${matchItem.dependency.version} (${matchItem.severity || "OSV match"})`,
          impact: "",
          remediation: "Upgrade dependency to a fixed version per OSV advisory.",
          cve_ids: matchItem.related_cve_ids.join(","),
          cwe_ids: "",
        },
      });
      setFindings((current) => [saved, ...current]);
      setSavedCandidateKeys((current) => ({ ...current, [key]: true }));
    } catch (err) {
      setAnalyzeError(String(err));
    }
  }

  async function handleSaveCandidate(candidate: StaticFindingCandidate) {
    if (!project) return;
    const key = `${candidate.rule_id}-${candidate.file}-${candidate.line}`;
    try {
      const saved = await invoke<FindingRecord>("save_finding", {
        finding: {
          id: "",
          title: candidate.title,
          severity: candidate.severity,
          status: "Open",
          target: analysisReport?.source ?? analyzeInput.trim(),
          project: project.name,
          scan_id: "",
          description: `Static analysis match (${candidate.rule_id}) in ${candidate.file}:${candidate.line}.`,
          evidence: candidate.snippet,
          impact: "",
          remediation: "Review and remediate the flagged code pattern.",
          cve_ids: "",
          cwe_ids: candidate.cwe_id,
        },
      });
      setFindings((current) => [saved, ...current]);
      setSavedCandidateKeys((current) => ({ ...current, [key]: true }));
    } catch (err) {
      setAnalyzeError(String(err));
    }
  }

  async function handleOpenReport(report: ReportRecord) {
    setReportError("");
    try {
      await invoke("open_report_file", { id: report.id });
    } catch (err) {
      setReportError(String(err));
    }
  }

  async function handleDeleteReport(report: ReportRecord) {
    if (!window.confirm(`Delete report "${report.name}"?`)) return;
    setReportError("");
    try {
      await invoke<boolean>("delete_report", { id: report.id });
      setReports((current) => current.filter((item) => item.id !== report.id));
    } catch (err) {
      setReportError(String(err));
    }
  }

  async function openBatchModal() {
    setBatchError("");
    setBatchSummary(null);
    setBatchProgress({});
    setBatchTarget(
      targets[0]?.name || project?.source_value || "",
    );
    setIsBatchOpen(true);
    try {
      const detected = await invoke<DetectedToolInfo[]>("detect_tools");
      const installed = detected.filter((t) => t.installed);
      setAvailableTools(installed);
      setSelectedToolIds(installed.map((t) => t.tool_id));
    } catch (err) {
      setBatchError(String(err));
    }
  }

  async function handleRunParallelScan(event: React.FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!project) return;
    const trimmedTarget = batchTarget.trim();
    if (!trimmedTarget) {
      setBatchError("Target is required.");
      return;
    }
    if (selectedToolIds.length === 0) {
      setBatchError("Select at least one installed tool.");
      return;
    }
    setBatchRunning(true);
    setBatchError("");
    setBatchSummary(null);
    setBatchProgress({});
    const unlisten = await listen<BatchScanProgress>(
      "batch-scan-progress",
      (evt) => {
        setBatchProgress((prev) => ({
          ...prev,
          [evt.payload.tool_id]: evt.payload,
        }));
      },
    );
    try {
      const summary = await invoke<BatchScanSummary>("run_parallel_scan", {
        request: {
          target: trimmedTarget,
          project: project.name,
          tool_ids: selectedToolIds,
          max_concurrency: 3,
        },
      });
      setBatchSummary(summary);
      const updatedScans = await invoke<BackendScanResult[]>("list_scans");
      setScans(updatedScans.filter((s) => s.project === project.name));
    } catch (err) {
      setBatchError(String(err));
    } finally {
      unlisten();
      setBatchRunning(false);
    }
  }

  async function handleDelete() {
    if (!project) return;
    if (!window.confirm(`Delete project "${project.name}"?`)) {
      return;
    }
    try {
      await invoke<boolean>("delete_project", { id: project.id });
      navigate("/projects");
    } catch (err) {
      setSettingsError(String(err));
    }
  }

  if (loading) {
    return (
      <div className="page">
        <div className="project-not-found card">
          <h2>Loading project...</h2>
        </div>
      </div>
    );
  }

  if (!project) {
    return (
      <div className="page">
        <div className="project-not-found card">
          <h1>Project Not Found</h1>
          <p>The project you're looking for doesn't exist.</p>
          <Link className="secondary-button" to="/projects">
            ← Back to Projects
          </Link>
        </div>
      </div>
    );
  }

  const criticalCount = findings.filter((f) => f.severity === "Critical").length;
  const newScanUrl = `/scans/new?project=${encodeURIComponent(project.name)}`;

  return (
    <div className="page project-details-page">
      <div className="project-details-header">
        <div>
          <Link className="back-link" to="/projects">
            ← Back to Projects
          </Link>

          <div className="project-title-row">
            <div>
              <h1>{project.name}</h1>
              <p>
                {APP_TYPE_LABELS[project.app_type] ?? "Web App"}
                {project.source_value ? ` · ${project.source_value}` : ""}
              </p>
              <p>{project.description || "No description provided."}</p>
            </div>

            <span
              className={`project-status project-status-${project.status.toLowerCase()}`}
            >
              <span className="status-dot" />
              {project.status}
            </span>
          </div>
        </div>

        <button
          className="primary-button"
          type="button"
          onClick={() => navigate(newScanUrl)}
        >
          + New Scan
        </button>
      </div>

      <nav className="project-tabs">
        {TABS.map((tab) => (
          <button
            key={tab}
            type="button"
            className={`project-tab ${
              activeTab === tab ? "project-tab-active" : ""
            }`}
            onClick={() => setActiveTab(tab)}
            style={{ background: "transparent", border: 0 }}
          >
            {tab}
          </button>
        ))}
      </nav>

      {activeTab === "Overview" && (
        <>
          <section className="project-summary-grid">
            <div className="card project-summary-card">
              <span>Targets</span>
              <strong>{targets.length}</strong>
              <small>Monitored targets</small>
            </div>

            <div className="card project-summary-card">
              <span>Scans</span>
              <strong>{scans.length}</strong>
              <small>Total assessments</small>
            </div>

            <div className="card project-summary-card">
              <span>Findings</span>
              <strong>{findings.length}</strong>
              <small>Discovered findings</small>
            </div>

            <div className="card project-summary-card project-critical-card">
              <span>Critical</span>
              <strong>{criticalCount}</strong>
              <small>Require attention</small>
            </div>
          </section>

          <div className="project-content-grid">
            <section className="card project-section">
              <div className="section-header">
                <div>
                  <h2>Targets</h2>
                  <p>Assets included in this assessment.</p>
                </div>
                <button
                  type="button"
                  className="section-action"
                  onClick={() => setActiveTab("Targets")}
                  style={{ background: "transparent", border: 0 }}
                >
                  View all →
                </button>
              </div>

              <div className="project-list">
                {targets.length === 0 ? (
                  <p>No targets linked to this project yet.</p>
                ) : (
                  targets.slice(0, 5).map((item) => (
                    <div
                      className="project-list-item"
                      key={item.id}
                      onClick={() => navigate(`/targets/${item.id}`)}
                      style={{ cursor: "pointer" }}
                    >
                      <div className="project-list-icon">◉</div>
                      <div className="project-list-content">
                        <strong>{item.name}</strong>
                        <span>{item.target_type}</span>
                      </div>
                      <span className="list-status">
                        <span className="status-dot" />
                        {item.status}
                      </span>
                    </div>
                  ))
                )}
              </div>
            </section>

            <section className="card project-section">
              <div className="section-header">
                <div>
                  <h2>Security Overview</h2>
                  <p>Current project security posture.</p>
                </div>
              </div>

              <div className="security-score">
                <div>
                  <span>Assessment Findings</span>
                  <strong>{findings.length}</strong>
                </div>

                <div className="security-progress">
                  <div
                    className="security-progress-bar"
                    style={{
                      width: `${
                        findings.length === 0
                          ? 0
                          : Math.max(15, 100 - criticalCount * 15)
                      }%`,
                    }}
                  />
                </div>

                <div className="security-meta">
                  <span>Critical findings</span>
                  <strong className="danger-text">{criticalCount}</strong>
                </div>
              </div>
            </section>
          </div>

          <section className="card project-section">
            <div className="section-header">
              <div>
                <h2>Recent Scans</h2>
                <p>Latest security assessments for this project.</p>
              </div>
              <button
                type="button"
                className="section-action"
                onClick={() => setActiveTab("Scans")}
                style={{ background: "transparent", border: 0 }}
              >
                View all →
              </button>
            </div>

            <div className="scan-list">
              {scans.length === 0 ? (
                <p>No scans recorded for this project yet.</p>
              ) : (
                scans.slice(0, 5).map((scan) => {
                  const progress = scan.status === "Completed" ? 100 : 0;
                  return (
                    <div className="scan-list-item" key={scan.scan_id}>
                      <div className="scan-icon">⌁</div>
                      <div className="scan-info">
                        <strong>{scan.name}</strong>
                        <span>{scan.target}</span>
                      </div>
                      <div className="scan-progress-container">
                        <div className="scan-progress">
                          <div
                            className="scan-progress-bar"
                            style={{ width: `${progress}%` }}
                          />
                        </div>
                        <span>{progress}%</span>
                      </div>
                      <span
                        className={`scan-status scan-status-${scan.status.toLowerCase()}`}
                      >
                        {scan.status}
                      </span>
                      <button
                        className="row-action"
                        type="button"
                        aria-label={`Open ${scan.name}`}
                        onClick={() => navigate(`/scans/${scan.scan_id}`)}
                      >
                        →
                      </button>
                    </div>
                  );
                })
              )}
            </div>
          </section>
        </>
      )}

      {activeTab === "Targets" && (
        <section className="card project-section">
          <div className="section-header">
            <div>
              <h2>Project Targets</h2>
              <p>Targets assigned to {project.name}.</p>
            </div>
            <div style={{ display: "flex", gap: "10px" }}>
              <button
                type="button"
                className="secondary-button"
                onClick={() => {
                  setAnalyzeError("");
                  if (project.app_type === "github_repo") {
                    setAnalyzeMode("git");
                    setAnalyzeInput(project.source_value || "");
                  } else if (project.app_type === "local_path") {
                    setAnalyzeMode("path");
                    setAnalyzeInput(project.source_value || "");
                  }
                  setIsAnalyzeOpen(true);
                }}
              >
                Analyze Codebase / Git
              </button>
              <button
                type="button"
                className="primary-button"
                onClick={() => {
                  setTargetError("");
                  setIsAddTargetOpen(true);
                }}
              >
                + Add Target
              </button>
            </div>
          </div>
          {targetError && (
            <p className="form-error" style={{ marginBottom: "12px" }}>
              {targetError}
            </p>
          )}
          <div className="project-list">
            {targets.length === 0 ? (
              <p>No targets assigned to this project yet.</p>
            ) : (
              targets.map((item) => (
                <div className="project-list-item" key={item.id}>
                  <div className="project-list-icon">◉</div>
                  <div className="project-list-content">
                    <strong>{item.name}</strong>
                    <span>
                      {item.target_type} · {item.status} · Last scanned:{" "}
                      {item.last_scanned}
                    </span>
                  </div>
                  <div style={{ display: "flex", gap: "8px" }}>
                    <button
                      type="button"
                      className="secondary-button danger-button"
                      onClick={() => handleDeleteTarget(item)}
                    >
                      Delete
                    </button>
                    <button
                      type="button"
                      className="row-action"
                      aria-label={`Open ${item.name}`}
                      onClick={() => navigate(`/targets/${item.id}`)}
                    >
                      →
                    </button>
                  </div>
                </div>
              ))
            )}
          </div>
        </section>
      )}

      {activeTab === "Scans" && (
        <section className="card project-section">
          <div className="section-header">
            <div>
              <h2>Project Scans</h2>
              <p>Assessments executed under {project.name}.</p>
            </div>
            <div style={{ display: "flex", gap: "10px" }}>
              <button
                type="button"
                className="secondary-button"
                onClick={openBatchModal}
              >
                Run Multi-Tool Scan
              </button>
              <button
                type="button"
                className="primary-button"
                onClick={() => navigate(newScanUrl)}
              >
                + New Scan
              </button>
            </div>
          </div>
          <div className="scan-list">
            {scans.length === 0 ? (
              <p>No scans recorded for this project.</p>
            ) : (
              scans.map((scan) => {
                const progress = scan.status === "Completed" ? 100 : 0;
                return (
                  <div className="scan-list-item" key={scan.scan_id}>
                    <div className="scan-icon">⌁</div>
                    <div className="scan-info">
                      <strong>{scan.name}</strong>
                      <span>
                        {scan.target} · {scan.tool_id}
                      </span>
                    </div>
                    <div className="scan-progress-container">
                      <div className="scan-progress">
                        <div
                          className="scan-progress-bar"
                          style={{ width: `${progress}%` }}
                        />
                      </div>
                      <span>{progress}%</span>
                    </div>
                    <span
                      className={`scan-status scan-status-${scan.status.toLowerCase()}`}
                    >
                      {scan.status}
                    </span>
                    <button
                      type="button"
                      className="row-action"
                      aria-label={`Open ${scan.name}`}
                      onClick={() => navigate(`/scans/${scan.scan_id}`)}
                    >
                      →
                    </button>
                  </div>
                );
              })
            )}
          </div>
        </section>
      )}

      {activeTab === "Findings" && (
        <section className="card project-section">
          <div className="section-header">
            <div>
              <h2>Project Findings</h2>
              <p>Vulnerabilities recorded under {project.name}.</p>
            </div>
            <Link
              className="primary-button"
              to={`/findings?new=1&project=${encodeURIComponent(project.name)}`}
            >
              + New Finding
            </Link>
          </div>
          <div className="project-list">
            {findings.length === 0 ? (
              <p>No findings recorded for this project.</p>
            ) : (
              findings.map((finding) => (
                <div className="project-list-item" key={finding.id}>
                  <div className="project-list-content">
                    <strong>{finding.title}</strong>
                    <span>
                      {finding.severity} · {finding.status} ·{" "}
                      {formatShortDate(finding.updated_at)}
                    </span>
                  </div>
                  <button
                    type="button"
                    className="row-action"
                    onClick={() => navigate(`/findings/${finding.id}`)}
                  >
                    →
                  </button>
                </div>
              ))
            )}
          </div>
        </section>
      )}

      {activeTab === "Reports" && (
        <section className="card project-section">
          <div className="section-header">
            <div>
              <h2>Reports</h2>
              <p>Generated reports scoped to {project.name}.</p>
            </div>
            <Link
              className="primary-button"
              to={`/reports?new=1&project=${encodeURIComponent(project.name)}`}
            >
              Generate Report
            </Link>
          </div>
          {reportError && (
            <p className="form-error" style={{ marginBottom: "12px" }}>
              {reportError}
            </p>
          )}
          <div className="project-list">
            {reports.length === 0 ? (
              <p>No reports have been generated for {project.name} yet.</p>
            ) : (
              reports.map((report) => (
                <div className="project-list-item" key={report.id}>
                  <div className="project-list-content">
                    <strong>{report.name}</strong>
                    <span>
                      {report.format.toUpperCase()} · {report.findings_count}{" "}
                      findings · {formatShortDate(report.created_at)}
                    </span>
                  </div>
                  <div style={{ display: "flex", gap: "8px" }}>
                    <button
                      type="button"
                      className="secondary-button"
                      onClick={() => handleOpenReport(report)}
                    >
                      Open
                    </button>
                    <button
                      type="button"
                      className="secondary-button danger-button"
                      onClick={() => handleDeleteReport(report)}
                    >
                      Delete
                    </button>
                  </div>
                </div>
              ))
            )}
          </div>
        </section>
      )}

      {activeTab === "Settings" && (
        <section className="card project-section">
          <div className="section-header">
            <div>
              <h2>Project Settings</h2>
              <p>Update details or remove this project.</p>
            </div>
          </div>

          <form onSubmit={handleSaveSettings}>
            <div className="form-field">
              <label htmlFor="edit-project-name">Project Name</label>
              <input
                id="edit-project-name"
                type="text"
                value={editName}
                onChange={(event) => setEditName(event.target.value)}
                disabled={saving}
              />
            </div>

            <div className="form-field">
              <label htmlFor="edit-project-desc">Description</label>
              <textarea
                id="edit-project-desc"
                value={editDescription}
                onChange={(event) => setEditDescription(event.target.value)}
                disabled={saving}
              />
            </div>

            <div className="form-field">
              <label htmlFor="edit-project-status">Status</label>
              <select
                id="edit-project-status"
                value={editStatus}
                onChange={(event) =>
                  setEditStatus(event.target.value as ProjectStatus)
                }
                disabled={saving}
              >
                <option value="Active">Active</option>
                <option value="Paused">Paused</option>
                <option value="Completed">Completed</option>
              </select>
            </div>

            {settingsError && <p className="form-error">{settingsError}</p>}
            {settingsMsg && (
              <p style={{ color: "#34d399", fontSize: "12px" }}>{settingsMsg}</p>
            )}

            <div style={{ display: "flex", gap: "10px", marginTop: "16px" }}>
              <button type="submit" className="primary-button" disabled={saving}>
                {saving ? "Saving..." : "Save Changes"}
              </button>
              <button
                type="button"
                className="secondary-button danger-button"
                onClick={handleDelete}
                disabled={saving}
              >
                Delete Project
              </button>
            </div>
          </form>
        </section>
      )}

      {isAddTargetOpen && (
        <div
          className="modal-overlay"
          role="presentation"
          onMouseDown={(event) => {
            if (event.target === event.currentTarget && !addingTarget) {
              setIsAddTargetOpen(false);
            }
          }}
        >
          <div
            className="modal"
            role="dialog"
            aria-modal="true"
            aria-labelledby="project-add-target-title"
          >
            <div className="modal-header">
              <div>
                <h2 id="project-add-target-title">Add Target</h2>
                <p>Add an asset to {project.name}.</p>
              </div>
              <button
                type="button"
                className="modal-close"
                onClick={() => setIsAddTargetOpen(false)}
                aria-label="Close"
                disabled={addingTarget}
              >
                ×
              </button>
            </div>

            <form onSubmit={handleAddTarget}>
              <div className="modal-body">
                <div className="form-field">
                  <label htmlFor="project-target-name">
                    Target Address <span className="required">*</span>
                  </label>
                  <input
                    id="project-target-name"
                    type="text"
                    value={newTargetName}
                    onChange={(event) => {
                      setNewTargetName(event.target.value);
                      if (targetError) setTargetError("");
                    }}
                    placeholder="https://example.com or 127.0.0.1"
                    autoFocus
                    disabled={addingTarget}
                  />
                  {targetError && (
                    <span className="form-error">{targetError}</span>
                  )}
                </div>

                <div className="form-field">
                  <label htmlFor="project-target-type">Target Type</label>
                  <select
                    id="project-target-type"
                    value={newTargetType}
                    onChange={(event) =>
                      setNewTargetType(event.target.value as TargetType)
                    }
                    disabled={addingTarget}
                  >
                    {TARGET_TYPES.map((t) => (
                      <option key={t} value={t}>
                        {t}
                      </option>
                    ))}
                  </select>
                </div>
              </div>

              <div className="modal-footer">
                <button
                  type="button"
                  className="secondary-button"
                  onClick={() => setIsAddTargetOpen(false)}
                  disabled={addingTarget}
                >
                  Cancel
                </button>
                <button
                  type="submit"
                  className="primary-button"
                  disabled={addingTarget || !newTargetName.trim()}
                >
                  {addingTarget ? "Adding..." : "Add Target"}
                </button>
              </div>
            </form>
          </div>
        </div>
      )}

      {isAnalyzeOpen && (
        <div
          className="modal-overlay"
          role="presentation"
          onMouseDown={(event) => {
            if (event.target === event.currentTarget && !analyzingCode) {
              setIsAnalyzeOpen(false);
            }
          }}
        >
          <div
            className="modal"
            style={{ width: "min(780px, 95vw)" }}
            role="dialog"
            aria-modal="true"
            aria-labelledby="project-analyze-code-title"
          >
            <div className="modal-header">
              <div>
                <h2 id="project-analyze-code-title">
                  Analyze Codebase or Git Repo
                </h2>
                <p>
                  Inspect languages, frameworks, manifests, and static security
                  patterns for {project.name}.
                </p>
              </div>
              <button
                type="button"
                className="modal-close"
                onClick={() => setIsAnalyzeOpen(false)}
                disabled={analyzingCode}
                aria-label="Close"
              >
                ×
              </button>
            </div>

            <div
              className="modal-body"
              style={{ maxHeight: "70vh", overflowY: "auto" }}
            >
              <form
                onSubmit={handleAnalyzeCode}
                style={{
                  display: "flex",
                  gap: "8px",
                  alignItems: "flex-end",
                  marginBottom: "14px",
                }}
              >
                <div className="form-field">
                  <select
                    value={analyzeMode}
                    onChange={(e) =>
                      setAnalyzeMode(e.target.value as "path" | "git")
                    }
                    disabled={analyzingCode}
                    aria-label="Source type"
                  >
                    <option value="path">Local Path</option>
                    <option value="git">Git URL</option>
                  </select>
                </div>
                <div className="form-field" style={{ flex: 1 }}>
                  <input
                    type="text"
                    value={analyzeInput}
                    onChange={(e) => setAnalyzeInput(e.target.value)}
                    placeholder={
                      analyzeMode === "git"
                        ? "https://github.com/org/repo.git"
                        : "C:\\path\\to\\project"
                    }
                    disabled={analyzingCode}
                    autoFocus
                  />
                </div>
                <button
                  type="submit"
                  className="primary-button"
                  disabled={analyzingCode || !analyzeInput.trim()}
                >
                  {analyzingCode ? "Analyzing..." : "Analyze"}
                </button>
              </form>

              {analyzeError && <p className="form-error">{analyzeError}</p>}

              {analysisReport && (
                <div className="cve-map-list">
                  <div className="cve-chip-row">
                    <span className="cve-chip">
                      Files: {analysisReport.context.files.length}
                    </span>
                    <span className="cve-chip">
                      Languages:{" "}
                      {analysisReport.context.languages.join(", ") || "None"}
                    </span>
                    {analysisReport.context.frameworks.length > 0 && (
                      <span className="cve-chip">
                        Frameworks:{" "}
                        {analysisReport.context.frameworks.join(", ")}
                      </span>
                    )}
                    <span className="cve-chip">
                      Static Leads: {analysisReport.candidates.length}
                    </span>
                    <span className="cve-chip">
                      Dependency Matches:{" "}
                      {(analysisReport.dependency_matches ?? []).length}
                    </span>
                  </div>

                  {(analysisReport.dependency_matches ?? []).length > 0 && (
                    <div className="cve-tech-list">
                      {(analysisReport.dependency_matches ?? []).map((m) => {
                        const key = `osv-${m.osv_id}-${m.dependency.name}`;
                        return (
                          <div key={key} className="cve-tech-item">
                            <div
                              className="cve-tech-head"
                              style={{ justifyContent: "space-between" }}
                            >
                              <div>
                                <strong>
                                  {m.dependency.name}@{m.dependency.version}
                                </strong>{" "}
                                <span className="cve-chip">{m.osv_id}</span>{" "}
                                <span className="cve-chip">
                                  {m.dependency.ecosystem}
                                </span>
                              </div>
                              <button
                                type="button"
                                className="secondary-button"
                                disabled={Boolean(savedCandidateKeys[key])}
                                onClick={() => handleSaveOsvMatch(m)}
                              >
                                {savedCandidateKeys[key]
                                  ? "Saved"
                                  : "Save as Finding"}
                              </button>
                            </div>
                            <p
                              style={{
                                margin: "6px 0 4px",
                                fontSize: "11px",
                                color: "#8f887c",
                              }}
                            >
                              {m.summary || "Vulnerable package range matched."}
                            </p>
                            {m.related_cve_ids.length > 0 && (
                              <code style={{ fontSize: "11px", color: "#b8b1a5" }}>
                                {m.related_cve_ids.join(", ")}
                              </code>
                            )}
                          </div>
                        );
                      })}
                    </div>
                  )}

                  {analysisReport.candidates.length === 0 ? (
                    <p style={{ color: "#8f887c", fontSize: "12px" }}>
                      No static security pattern matches found.
                    </p>
                  ) : (
                    <div className="cve-tech-list">
                      {analysisReport.candidates.map((cand) => {
                        const key = `${cand.rule_id}-${cand.file}-${cand.line}`;
                        return (
                          <div key={key} className="cve-tech-item">
                            <div
                              className="cve-tech-head"
                              style={{ justifyContent: "space-between" }}
                            >
                              <div>
                                <strong>{cand.title}</strong>{" "}
                                <span className="cve-chip">{cand.severity}</span>{" "}
                                <span className="cve-chip">{cand.cwe_id}</span>
                              </div>
                              <div style={{ display: "flex", gap: "6px" }}>
                                <button
                                  type="button"
                                  className="secondary-button"
                                  disabled={verifyingKey === key}
                                  onClick={() => handleVerifyCandidate(cand)}
                                >
                                  {verifyingKey === key
                                    ? "Verifying..."
                                    : "Verify with AI"}
                                </button>
                                <button
                                  type="button"
                                  className="secondary-button"
                                  disabled={Boolean(savedCandidateKeys[key])}
                                  onClick={() => handleSaveCandidate(cand)}
                                >
                                  {savedCandidateKeys[key]
                                    ? "Saved"
                                    : "Save as Finding"}
                                </button>
                              </div>
                            </div>
                            <p
                              style={{
                                margin: "6px 0 4px",
                                fontSize: "11px",
                                color: "#8f887c",
                              }}
                            >
                              {cand.file}:{cand.line}
                            </p>
                            <code style={{ fontSize: "11px", color: "#b8b1a5" }}>
                              {cand.snippet}
                            </code>
                            {justifyErrors[key] && (
                              <p
                                className="form-error"
                                style={{ marginTop: "6px", fontSize: "11px" }}
                              >
                                AI verify failed: {justifyErrors[key]}
                              </p>
                            )}
                            {justifications[key] && (
                              <div
                                style={{
                                  marginTop: "6px",
                                  padding: "6px 8px",
                                  borderRadius: "4px",
                                  border: "1px solid #2b2925",
                                  fontSize: "11px",
                                  color: justifications[key].is_likely_valid
                                    ? "#f5b87a"
                                    : "#7dd3fc",
                                }}
                              >
                                <strong>
                                  {justifications[key].is_likely_valid
                                    ? "Likely Valid Issue"
                                    : "Likely False Positive"}
                                  :
                                </strong>{" "}
                                {justifications[key].reasoning}
                              </div>
                            )}
                          </div>
                        );
                      })}
                    </div>
                  )}
                </div>
              )}
            </div>
          </div>
        </div>
      )}

      {isBatchOpen && (
        <div
          className="modal-overlay"
          role="presentation"
          onMouseDown={(event) => {
            if (event.target === event.currentTarget && !batchRunning) {
              setIsBatchOpen(false);
            }
          }}
        >
          <div
            className="modal"
            style={{ width: "min(720px, 95vw)" }}
            role="dialog"
            aria-modal="true"
            aria-labelledby="batch-scan-title"
          >
            <div className="modal-header">
              <div>
                <h2 id="batch-scan-title">Run Multi-Tool Parallel Scan</h2>
                <p>
                  Execute multiple installed tools concurrently against a target
                  and auto-extract CVEs/KEV matches.
                </p>
              </div>
              <button
                type="button"
                className="modal-close"
                onClick={() => setIsBatchOpen(false)}
                disabled={batchRunning}
                aria-label="Close"
              >
                ×
              </button>
            </div>

            <form onSubmit={handleRunParallelScan}>
              <div className="modal-body" style={{ maxHeight: "65vh", overflowY: "auto" }}>
                <div className="form-field">
                  <label htmlFor="batch-target">Target</label>
                  <input
                    id="batch-target"
                    type="text"
                    value={batchTarget}
                    onChange={(e) => setBatchTarget(e.target.value)}
                    placeholder="https://example.com or 127.0.0.1"
                    disabled={batchRunning}
                  />
                </div>

                <div className="form-field">
                  <label>
                    Installed Tools ({selectedToolIds.length} selected)
                  </label>
                  {availableTools.length === 0 ? (
                    <p style={{ color: "#8f887c", fontSize: "12px" }}>
                      No security tools detected on PATH yet. Install tools or
                      add custom tools under Tools.
                    </p>
                  ) : (
                    <div style={{ display: "flex", flexWrap: "wrap", gap: "8px" }}>
                      {availableTools.map((tool) => {
                        const checked = selectedToolIds.includes(tool.tool_id);
                        const prog = batchProgress[tool.tool_id];
                        return (
                          <label
                            key={tool.tool_id}
                            className="cve-chip"
                            style={{ cursor: "pointer", display: "inline-flex", gap: "6px", alignItems: "center" }}
                          >
                            <input
                              type="checkbox"
                              checked={checked}
                              disabled={batchRunning}
                              onChange={() =>
                                setSelectedToolIds((prev) =>
                                  checked
                                    ? prev.filter((id) => id !== tool.tool_id)
                                    : [...prev, tool.tool_id],
                                )
                              }
                            />
                            <span>
                              {tool.tool_id}
                              {prog ? ` (${prog.status})` : ""}
                            </span>
                          </label>
                        );
                      })}
                    </div>
                  )}
                </div>

                {batchError && <p className="form-error">{batchError}</p>}

                {batchSummary && (
                  <div className="cve-map-list" style={{ marginTop: "10px" }}>
                    <div className="cve-chip-row">
                      <span className="cve-chip">
                        Tools finished: {batchSummary.results.length}
                      </span>
                      <span className="cve-chip">
                        Extracted CVEs: {batchSummary.extracted_cve_ids.length}
                      </span>
                      {batchSummary.kev_matches.length > 0 && (
                        <span className="cve-chip cve-chip-kev">
                          KEV Matches: {batchSummary.kev_matches.length}
                        </span>
                      )}
                    </div>
                    {batchSummary.results.map((r) => (
                      <div key={r.tool_id} className="cve-tech-item">
                        <div
                          className="cve-tech-head"
                          style={{ justifyContent: "space-between" }}
                        >
                          <strong>
                            {r.tool_id} — {r.status}
                          </strong>
                          {r.scan_id && (
                            <button
                              type="button"
                              className="secondary-button"
                              onClick={() => navigate(`/scans/${r.scan_id}`)}
                            >
                              View Output →
                            </button>
                          )}
                        </div>
                        {r.error && (
                          <p style={{ margin: "4px 0 0", fontSize: "11px", color: "#c95c5c" }}>
                            {r.error}
                          </p>
                        )}
                        {r.cve_ids.length > 0 && (
                          <p style={{ margin: "4px 0 0", fontSize: "11px", color: "#c9a45c" }}>
                            CVEs: {r.cve_ids.join(", ")}
                          </p>
                        )}
                      </div>
                    ))}
                  </div>
                )}
              </div>

              <div className="modal-footer">
                <button
                  type="button"
                  className="secondary-button"
                  onClick={() => setIsBatchOpen(false)}
                  disabled={batchRunning}
                >
                  Close
                </button>
                <button
                  type="submit"
                  className="primary-button"
                  disabled={batchRunning || selectedToolIds.length === 0 || !batchTarget.trim()}
                >
                  {batchRunning ? "Running Parallel Scans..." : "Run Selected in Parallel"}
                </button>
              </div>
            </form>
          </div>
        </div>
      )}
    </div>
  );
}
