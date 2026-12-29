import { useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useNavigate } from "react-router-dom";

import type { TargetStatus, TargetType } from "../types/target";
import {
  type CodeAnalysisReport,
  type FindingRecord,
  type ProjectRecord,
  type StaticFindingCandidate,
  type TargetRecord,
} from "../data/workspace";

const PAGE_SIZE = 10;

const targetTypes: Array<"All types" | TargetType> = [
  "All types",
  "Web Application",
  "API",
  "Network",
  "Host",
];

const targetStatuses: Array<"All statuses" | TargetStatus> = [
  "All statuses",
  "Active",
  "Paused",
  "Inactive",
];

function TargetIcon({ type }: { type: TargetType }) {
  return (
    <div className="target-icon" aria-hidden="true">
      {type === "Web Application" && "◈"}
      {type === "API" && "⌁"}
      {type === "Network" && "◎"}
      {type === "Host" && "◇"}
    </div>
  );
}

function StatusIndicator({ status }: { status: TargetStatus }) {
  return (
    <span className={`target-status target-status-${status.toLowerCase()}`}>
      <span className="target-status-dot" />
      {status}
    </span>
  );
}

interface AddTargetModalProps {
  projectNames: string[];
  onClose: () => void;
  onCreate: (target: TargetRecord) => void;
}

function AddTargetModal({
  projectNames,
  onClose,
  onCreate,
}: AddTargetModalProps) {
  const [name, setName] = useState("");
  const [type, setType] = useState<TargetType>("Web Application");
  const [project, setProject] = useState(projectNames[0] ?? "");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");

  async function handleSubmit(event: React.FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const trimmedName = name.trim();
    if (!trimmedName) {
      setError("Target address is required.");
      return;
    }

    setSaving(true);
    setError("");
    try {
      const saved = await invoke<TargetRecord>("save_target", {
        target: {
          id: "",
          name: trimmedName,
          target_type: type,
          project: project.trim() || "Default",
          status: "Active",
          last_scanned: "Never",
        },
      });
      onCreate(saved);
    } catch (err) {
      setError(String(err));
    } finally {
      setSaving(false);
    }
  }

  return (
    <div
      className="modal-overlay"
      role="presentation"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget && !saving) {
          onClose();
        }
      }}
    >
      <div
        className="modal"
        role="dialog"
        aria-modal="true"
        aria-labelledby="add-target-title"
      >
        <div className="modal-header">
          <div>
            <h2 id="add-target-title">Add Target</h2>
            <p>Add an asset to your security assessment workspace.</p>
          </div>
          <button
            type="button"
            className="modal-close"
            onClick={onClose}
            aria-label="Close"
            disabled={saving}
          >
            ×
          </button>
        </div>

        <form onSubmit={handleSubmit}>
          <div className="modal-body">
            <div className="form-field">
              <label htmlFor="target-name">
                Target Address <span className="required">*</span>
              </label>
              <input
                id="target-name"
                type="text"
                value={name}
                onChange={(event) => {
                  setName(event.target.value);
                  if (error) setError("");
                }}
                placeholder="https://example.com or 127.0.0.1"
                autoFocus
                disabled={saving}
              />
              <span className="form-hint">
                Enter a URL, hostname, IP address, or network range.
              </span>
              {error && <span className="form-error">{error}</span>}
            </div>

            <div className="form-row">
              <div className="form-field">
                <label htmlFor="target-type">Target Type</label>
                <select
                  id="target-type"
                  value={type}
                  onChange={(event) => setType(event.target.value as TargetType)}
                  disabled={saving}
                >
                  {targetTypes
                    .filter((t) => t !== "All types")
                    .map((t) => (
                      <option key={t} value={t}>
                        {t}
                      </option>
                    ))}
                </select>
              </div>

              <div className="form-field">
                <label htmlFor="target-project">Project</label>
                <input
                  id="target-project"
                  type="text"
                  list="target-project-options"
                  value={project}
                  onChange={(event) => setProject(event.target.value)}
                  placeholder="Default"
                  disabled={saving}
                />
                <datalist id="target-project-options">
                  {projectNames.map((pname) => (
                    <option key={pname} value={pname} />
                  ))}
                </datalist>
              </div>
            </div>
          </div>

          <div className="modal-footer">
            <button
              type="button"
              className="secondary-button"
              onClick={onClose}
              disabled={saving}
            >
              Cancel
            </button>
            <button
              type="submit"
              className="primary-button"
              disabled={saving || !name.trim()}
            >
              {saving ? "Adding..." : "Add Target"}
            </button>
          </div>
        </form>
      </div>
    </div>
  );
}

export default function Targets() {
  const navigate = useNavigate();

  const [targets, setTargets] = useState<TargetRecord[]>([]);
  const [projects, setProjects] = useState<ProjectRecord[]>([]);
  const [findings, setFindings] = useState<FindingRecord[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");

  const [search, setSearch] = useState("");
  const [typeFilter, setTypeFilter] = useState<"All types" | TargetType>("All types");
  const [statusFilter, setStatusFilter] = useState<"All statuses" | TargetStatus>(
    "All statuses",
  );
  const [page, setPage] = useState(1);
  const [isAddTargetOpen, setIsAddTargetOpen] = useState(false);

  const [isAnalyzeOpen, setIsAnalyzeOpen] = useState(false);
  const [analyzeMode, setAnalyzeMode] = useState<"path" | "git">("path");
  const [analyzeInput, setAnalyzeInput] = useState("");
  const [analyzingCode, setAnalyzingCode] = useState(false);
  const [analyzeError, setAnalyzeError] = useState("");
  const [analysisReport, setAnalysisReport] =
    useState<CodeAnalysisReport | null>(null);
  const [savedCandidateKey, setSavedCandidateKey] = useState<string | null>(
    null,
  );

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

  async function handleSaveCandidate(candidate: StaticFindingCandidate) {
    const key = `${candidate.rule_id}-${candidate.file}-${candidate.line}`;
    try {
      const saved = await invoke<FindingRecord>("save_finding", {
        finding: {
          id: "",
          title: candidate.title,
          severity: candidate.severity,
          status: "Open",
          target: analysisReport?.source ?? analyzeInput.trim(),
          project: projects[0]?.name ?? "Default",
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
      setSavedCandidateKey(key);
    } catch (err) {
      setAnalyzeError(String(err));
    }
  }

  useEffect(() => {
    let cancelled = false;
    async function load() {
      try {
        setLoading(true);
        setError("");
        const [tList, pList, fList] = await Promise.all([
          invoke<TargetRecord[]>("list_targets"),
          invoke<ProjectRecord[]>("list_projects"),
          invoke<FindingRecord[]>("list_findings"),
        ]);
        if (!cancelled) {
          setTargets(tList);
          setProjects(pList);
          setFindings(fList);
        }
      } catch (err) {
        if (!cancelled) setError(String(err));
      } finally {
        if (!cancelled) setLoading(false);
      }
    }
    load();
    return () => {
      cancelled = true;
    };
  }, []);

  const enriched = useMemo(() => {
    return targets.map((target) => {
      const targetFindings = findings.filter((f) => f.target === target.name);
      return {
        ...target,
        findingsCount: targetFindings.length,
        criticalCount: targetFindings.filter((f) => f.severity === "Critical")
          .length,
      };
    });
  }, [targets, findings]);

  const filteredTargets = useMemo(() => {
    const query = search.trim().toLowerCase();
    return enriched.filter((target) => {
      const matchesSearch =
        !query ||
        target.name.toLowerCase().includes(query) ||
        target.project.toLowerCase().includes(query) ||
        target.target_type.toLowerCase().includes(query);
      const matchesType =
        typeFilter === "All types" || target.target_type === typeFilter;
      const matchesStatus =
        statusFilter === "All statuses" || target.status === statusFilter;
      return matchesSearch && matchesType && matchesStatus;
    });
  }, [enriched, search, typeFilter, statusFilter]);

  const totalPages = Math.max(1, Math.ceil(filteredTargets.length / PAGE_SIZE));
  const safePage = Math.min(page, totalPages);
  const pageItems = filteredTargets.slice(
    (safePage - 1) * PAGE_SIZE,
    safePage * PAGE_SIZE,
  );

  function handleCreateTarget(target: TargetRecord) {
    setTargets((current) => [target, ...current]);
    setPage(1);
    setIsAddTargetOpen(false);
  }

  return (
    <div className="page targets-page">
      <div className="page-header">
        <div>
          <h1>Targets</h1>
          <p>Manage the assets included in your security assessments.</p>
        </div>

        <div style={{ display: "flex", gap: "10px" }}>
          <button
            className="secondary-button"
            type="button"
            onClick={() => setIsAnalyzeOpen(true)}
          >
            Analyze Codebase / Git
          </button>

          <button
            className="primary-button"
            type="button"
            onClick={() => setIsAddTargetOpen(true)}
          >
            <span>+</span>
            Add Target
          </button>
        </div>
      </div>

      <section className="card targets-card">
        <div className="targets-toolbar">
          <div className="search-wrapper">
            <span className="search-icon" aria-hidden="true">
              ⌕
            </span>
            <input
              type="text"
              value={search}
              onChange={(event) => {
                setSearch(event.target.value);
                setPage(1);
              }}
              placeholder="Search targets..."
              aria-label="Search targets"
            />
          </div>

          <div className="target-filters">
            <select
              value={typeFilter}
              onChange={(event) => {
                setTypeFilter(event.target.value as "All types" | TargetType);
                setPage(1);
              }}
              aria-label="Filter by target type"
            >
              {targetTypes.map((type) => (
                <option key={type} value={type}>
                  {type}
                </option>
              ))}
            </select>

            <select
              value={statusFilter}
              onChange={(event) => {
                setStatusFilter(
                  event.target.value as "All statuses" | TargetStatus,
                );
                setPage(1);
              }}
              aria-label="Filter by target status"
            >
              {targetStatuses.map((status) => (
                <option key={status} value={status}>
                  {status}
                </option>
              ))}
            </select>
          </div>
        </div>

        {error && (
          <div className="new-scan-error" role="alert" style={{ margin: "16px 18px" }}>
            {error}
          </div>
        )}

        <div className="targets-table-wrapper">
          <table className="targets-table">
            <thead>
              <tr>
                <th>Target</th>
                <th>Type</th>
                <th>Project</th>
                <th>Findings</th>
                <th>Critical</th>
                <th>Status</th>
                <th>Last Scanned</th>
                <th />
              </tr>
            </thead>

            <tbody>
              {loading ? (
                <tr>
                  <td colSpan={8}>
                    <div className="empty-state">
                      <strong>Loading targets...</strong>
                    </div>
                  </td>
                </tr>
              ) : (
                pageItems.map((target) => (
                  <tr
                    key={target.id}
                    onDoubleClick={() => navigate(`/targets/${target.id}`)}
                  >
                    <td>
                      <div className="target-name-cell">
                        <TargetIcon type={target.target_type} />
                        <div className="target-name-content">
                          <span className="target-name">{target.name}</span>
                          <span className="target-id">{target.id}</span>
                        </div>
                      </div>
                    </td>
                    <td>
                      <span className="target-type">{target.target_type}</span>
                    </td>
                    <td>
                      <span className="target-project">{target.project}</span>
                    </td>
                    <td>
                      <span className="target-findings">{target.findingsCount}</span>
                    </td>
                    <td>
                      <span
                        className={
                          target.criticalCount > 0
                            ? "target-critical"
                            : "target-critical zero"
                        }
                      >
                        {target.criticalCount}
                      </span>
                    </td>
                    <td>
                      <StatusIndicator status={target.status} />
                    </td>
                    <td>
                      <span className="target-last-scanned">
                        {target.last_scanned}
                      </span>
                    </td>
                    <td>
                      <button
                        className="table-action"
                        type="button"
                        aria-label={`Open ${target.name}`}
                        onClick={() => navigate(`/targets/${target.id}`)}
                      >
                        →
                      </button>
                    </td>
                  </tr>
                ))
              )}

              {!loading && filteredTargets.length === 0 && (
                <tr>
                  <td colSpan={8}>
                    <div className="empty-state">
                      <div className="empty-state-icon" aria-hidden="true">
                        ⌕
                      </div>
                      <strong>No targets found</strong>
                      <span>
                        {targets.length === 0
                          ? "Add your first target to get started."
                          : "Try changing your search or filters."}
                      </span>
                    </div>
                  </td>
                </tr>
              )}
            </tbody>
          </table>
        </div>

        <div className="targets-footer">
          <span>
            Showing {filteredTargets.length} of {targets.length} targets
          </span>

          <div className="pagination">
            <button
              type="button"
              disabled={safePage <= 1}
              onClick={() => setPage((p) => Math.max(1, p - 1))}
              aria-label="Previous page"
            >
              ←
            </button>
            <button type="button" className="active" aria-current="page">
              {safePage}
            </button>
            <button
              type="button"
              disabled={safePage >= totalPages}
              onClick={() => setPage((p) => Math.min(totalPages, p + 1))}
              aria-label="Next page"
            >
              →
            </button>
          </div>
        </div>
      </section>

      {isAddTargetOpen && (
        <AddTargetModal
          projectNames={projects.map((p) => p.name)}
          onClose={() => setIsAddTargetOpen(false)}
          onCreate={handleCreateTarget}
        />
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
            aria-labelledby="analyze-code-title"
          >
            <div className="modal-header">
              <div>
                <h2 id="analyze-code-title">Analyze Codebase or Git Repo</h2>
                <p>
                  Inspect languages, frameworks, manifests, and static security
                  patterns.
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

            <div className="modal-body" style={{ maxHeight: "70vh", overflowY: "auto" }}>
              <form
                onSubmit={handleAnalyzeCode}
                style={{ display: "flex", gap: "8px", alignItems: "flex-end", marginBottom: "14px" }}
              >
                <div className="form-field">
                  <select
                    value={analyzeMode}
                    onChange={(e) => setAnalyzeMode(e.target.value as "path" | "git")}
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
                  </div>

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
                              <button
                                type="button"
                                className="secondary-button"
                                onClick={() => handleSaveCandidate(cand)}
                              >
                                {savedCandidateKey === key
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
                              {cand.file}:{cand.line}
                            </p>
                            <code style={{ fontSize: "11px", color: "#b8b1a5" }}>
                              {cand.snippet}
                            </code>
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
    </div>
  );
}
