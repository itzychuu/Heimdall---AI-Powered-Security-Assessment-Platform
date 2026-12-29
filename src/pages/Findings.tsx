import { useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useNavigate, useSearchParams } from "react-router-dom";

import type { FindingSeverity, FindingStatus } from "../types/finding";
import {
  cvssToSeverity,
  formatMitigationsText,
  formatShortDate,
  type CveMappingResult,
  type FindingRecord,
} from "../data/workspace";
import CveMappingCard from "../components/ui/CveMappingCard";

const PAGE_SIZE = 10;

const severityOptions: Array<"All severities" | FindingSeverity> = [
  "All severities",
  "Critical",
  "High",
  "Medium",
  "Low",
  "Info",
];

const statusOptions: Array<"All statuses" | FindingStatus> = [
  "All statuses",
  "Open",
  "In Progress",
  "Resolved",
  "Accepted",
  "False Positive",
];

const severityOrder: Record<FindingSeverity, number> = {
  Critical: 0,
  High: 1,
  Medium: 2,
  Low: 3,
  Info: 4,
};

function FindingIcon({ severity }: { severity: FindingSeverity }) {
  return (
    <div
      className={`finding-icon finding-icon-${severity.toLowerCase()}`}
      aria-hidden="true"
    >
      &#9670;
    </div>
  );
}

function SeverityBadge({ severity }: { severity: FindingSeverity }) {
  return (
    <span className={`finding-severity finding-severity-${severity.toLowerCase()}`}>
      {severity}
    </span>
  );
}

function StatusIndicator({ status }: { status: FindingStatus }) {
  const statusClass = status.toLowerCase().replace(/\s+/g, "-");
  return (
    <span className={`finding-status finding-status-${statusClass}`}>
      <span className="finding-status-dot" />
      {status}
    </span>
  );
}

interface NewFindingModalProps {
  initialTarget: string;
  initialProject: string;
  initialScanId: string;
  onClose: () => void;
  onCreated: (finding: FindingRecord) => void;
}

function NewFindingModal({
  initialTarget,
  initialProject,
  initialScanId,
  onClose,
  onCreated,
}: NewFindingModalProps) {
  const [title, setTitle] = useState("");
  const [severity, setSeverity] = useState<FindingSeverity>("Medium");
  const [status, setStatus] = useState<FindingStatus>("Open");
  const [target, setTarget] = useState(initialTarget);
  const [project, setProject] = useState(initialProject);
  const [scanId, setScanId] = useState(initialScanId);
  const [cveIds, setCveIds] = useState("");
  const [cweIds, setCweIds] = useState("");
  const [description, setDescription] = useState("");
  const [evidence, setEvidence] = useState("");
  const [impact, setImpact] = useState("");
  const [remediation, setRemediation] = useState("");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");

  async function handleSubmit(event: React.FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const trimmedTitle = title.trim();
    if (!trimmedTitle) {
      setError("Finding title is required.");
      return;
    }

    setSaving(true);
    setError("");
    try {
      const saved = await invoke<FindingRecord>("save_finding", {
        finding: {
          id: "",
          title: trimmedTitle,
          severity,
          status,
          target: target.trim(),
          project: project.trim() || "Default",
          scan_id: scanId.trim(),
          cve_ids: cveIds.trim(),
          cwe_ids: cweIds.trim(),
          description: description.trim(),
          evidence: evidence.trim(),
          impact: impact.trim(),
          remediation: remediation.trim(),
        },
      });
      onCreated(saved);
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
        aria-labelledby="new-finding-title"
      >
        <div className="modal-header">
          <div>
            <h2 id="new-finding-title">New Finding</h2>
            <p>Record a security finding from an assessment.</p>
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
          <div className="modal-body" style={{ maxHeight: "65vh", overflowY: "auto" }}>
            <div className="form-field">
              <label htmlFor="finding-title">
                Title <span className="required">*</span>
              </label>
              <input
                id="finding-title"
                type="text"
                value={title}
                onChange={(event) => {
                  setTitle(event.target.value);
                  if (error) setError("");
                }}
                placeholder="e.g. Exposed Admin Interface"
                autoFocus
                disabled={saving}
              />
            </div>

            <div className="form-row">
              <div className="form-field">
                <label htmlFor="finding-severity">Severity</label>
                <select
                  id="finding-severity"
                  value={severity}
                  onChange={(event) =>
                    setSeverity(event.target.value as FindingSeverity)
                  }
                  disabled={saving}
                >
                  {severityOptions
                    .filter((s) => s !== "All severities")
                    .map((s) => (
                      <option key={s} value={s}>
                        {s}
                      </option>
                    ))}
                </select>
              </div>

              <div className="form-field">
                <label htmlFor="finding-status">Status</label>
                <select
                  id="finding-status"
                  value={status}
                  onChange={(event) =>
                    setStatus(event.target.value as FindingStatus)
                  }
                  disabled={saving}
                >
                  {statusOptions
                    .filter((s) => s !== "All statuses")
                    .map((s) => (
                      <option key={s} value={s}>
                        {s}
                      </option>
                    ))}
                </select>
              </div>
            </div>

            <div className="form-row">
              <div className="form-field">
                <label htmlFor="finding-target">Target</label>
                <input
                  id="finding-target"
                  type="text"
                  value={target}
                  onChange={(event) => setTarget(event.target.value)}
                  placeholder="https://example.com or 127.0.0.1"
                  disabled={saving}
                />
              </div>

              <div className="form-field">
                <label htmlFor="finding-project">Project</label>
                <input
                  id="finding-project"
                  type="text"
                  value={project}
                  onChange={(event) => setProject(event.target.value)}
                  placeholder="Default"
                  disabled={saving}
                />
              </div>
            </div>

            <div className="form-field">
              <label htmlFor="finding-scan">Scan ID</label>
              <input
                id="finding-scan"
                type="text"
                value={scanId}
                onChange={(event) => setScanId(event.target.value)}
                placeholder="Optional scan reference"
                disabled={saving}
              />
            </div>

            <div className="form-row">
              <div className="form-field">
                <label htmlFor="finding-cves">CVE IDs</label>
                <input
                  id="finding-cves"
                  type="text"
                  value={cveIds}
                  onChange={(event) => setCveIds(event.target.value)}
                  placeholder="CVE-2024-1234, ..."
                  disabled={saving}
                />
              </div>

              <div className="form-field">
                <label htmlFor="finding-cwes">CWE IDs</label>
                <input
                  id="finding-cwes"
                  type="text"
                  value={cweIds}
                  onChange={(event) => setCweIds(event.target.value)}
                  placeholder="CWE-89, CWE-79"
                  disabled={saving}
                />
              </div>
            </div>

            <div className="form-field">
              <label htmlFor="finding-description">Description</label>
              <textarea
                id="finding-description"
                value={description}
                onChange={(event) => setDescription(event.target.value)}
                disabled={saving}
              />
            </div>

            <div className="form-field">
              <label htmlFor="finding-evidence">Evidence</label>
              <textarea
                id="finding-evidence"
                value={evidence}
                onChange={(event) => setEvidence(event.target.value)}
                disabled={saving}
              />
            </div>

            <div className="form-field">
              <label htmlFor="finding-impact">Impact</label>
              <textarea
                id="finding-impact"
                value={impact}
                onChange={(event) => setImpact(event.target.value)}
                disabled={saving}
              />
            </div>

            <div className="form-field">
              <label htmlFor="finding-remediation">Remediation</label>
              <textarea
                id="finding-remediation"
                value={remediation}
                onChange={(event) => setRemediation(event.target.value)}
                disabled={saving}
              />
            </div>

            {error && <span className="form-error">{error}</span>}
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
              disabled={saving || !title.trim()}
            >
              {saving ? "Saving..." : "Save Finding"}
            </button>
          </div>
        </form>
      </div>
    </div>
  );
}

interface CveLookupModalProps {
  onClose: () => void;
  onSaved: (finding: FindingRecord) => void;
}

function CveLookupModal({ onClose, onSaved }: CveLookupModalProps) {
  const [query, setQuery] = useState("");
  const [results, setResults] = useState<CveMappingResult[]>([]);
  const [searching, setSearching] = useState(false);
  const [searched, setSearched] = useState(false);
  const [savingId, setSavingId] = useState<string | null>(null);
  const [error, setError] = useState("");

  async function handleSearch(event: React.FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const trimmed = query.trim();
    if (!trimmed) return;

    setSearching(true);
    setError("");
    setSearched(false);
    try {
      const list = await invoke<CveMappingResult[]>("search_cve_database", {
        query: trimmed,
        limit: 15,
      });
      setResults(list);
      setSearched(true);
    } catch (err) {
      setError(String(err));
    } finally {
      setSearching(false);
    }
  }

  async function handleSave(mapped: CveMappingResult) {
    setSavingId(mapped.cve_id);
    setError("");
    try {
      const saved = await invoke<FindingRecord>("save_finding", {
        finding: {
          id: "",
          title: `${mapped.cve_id}${mapped.kev ? " (CISA KEV)" : ""}`,
          severity: cvssToSeverity(mapped.cvss_score),
          status: "Open",
          target: "",
          project: "Default",
          scan_id: "",
          description: mapped.description,
          evidence: "Added from local CVE database lookup.",
          impact:
            mapped.cvss_score !== null
              ? `CVSS base score ${mapped.cvss_score.toFixed(1)}.`
              : "",
          remediation: formatMitigationsText(mapped),
          cve_ids: mapped.cve_id,
          cwe_ids: mapped.cwe_ids.join(","),
        },
      });
      onSaved(saved);
    } catch (err) {
      setError(String(err));
    } finally {
      setSavingId(null);
    }
  }

  return (
    <div
      className="modal-overlay"
      role="presentation"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget && !searching) {
          onClose();
        }
      }}
    >
      <div
        className="modal"
        style={{ width: "min(780px, 95vw)" }}
        role="dialog"
        aria-modal="true"
        aria-labelledby="cve-lookup-title"
      >
        <div className="modal-header">
          <div>
            <h2 id="cve-lookup-title">CVE Lookup</h2>
            <p>
              Search your local Heimdall DB by CVE ID, CWE ID, or keyword and
              inspect ATT&amp;CK/CAPEC mappings.
            </p>
          </div>
          <button
            type="button"
            className="modal-close"
            onClick={onClose}
            aria-label="Close"
          >
            ×
          </button>
        </div>

        <div className="modal-body" style={{ maxHeight: "70vh", overflowY: "auto" }}>
          <form onSubmit={handleSearch} style={{ display: "flex", gap: "8px", marginBottom: "14px", alignItems: "flex-end" }}>
            <div className="form-field" style={{ flex: 1 }}>
              <input
                type="text"
                value={query}
                onChange={(event) => setQuery(event.target.value)}
                placeholder="e.g. CVE-2024-3094, CWE-89, or sql injection"
                aria-label="Search CVE database"
                autoFocus
              />
            </div>
            <button
              type="submit"
              className="primary-button"
              disabled={searching || !query.trim()}
            >
              {searching ? "Searching..." : "Search"}
            </button>
          </form>

          {error && <p className="form-error">{error}</p>}

          {searched && results.length === 0 && (
            <p style={{ color: "#8f887c", fontSize: "12px" }}>
              No matching CVEs found in the local database.
            </p>
          )}

          {results.length > 0 && (
            <div className="cve-map-list">
              {results.map((mapped) => (
                <CveMappingCard
                  key={mapped.cve_id}
                  result={mapped}
                  actions={
                    <button
                      type="button"
                      className="primary-button"
                      onClick={() => handleSave(mapped)}
                      disabled={savingId === mapped.cve_id}
                    >
                      {savingId === mapped.cve_id
                        ? "Saving..."
                        : "Save as Finding"}
                    </button>
                  }
                />
              ))}
            </div>
          )}
        </div>
      </div>
    </div>
  );
}

export default function Findings() {
  const navigate = useNavigate();
  const [searchParams, setSearchParams] = useSearchParams();

  const [findings, setFindings] = useState<FindingRecord[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");

  const [search, setSearch] = useState("");
  const [severityFilter, setSeverityFilter] = useState<
    "All severities" | FindingSeverity
  >("All severities");
  const [statusFilter, setStatusFilter] = useState<
    "All statuses" | FindingStatus
  >("All statuses");
  const [sortBy, setSortBy] = useState<"severity" | "title" | "recent">(
    "severity",
  );
  const [page, setPage] = useState(1);

  const [isModalOpen, setIsModalOpen] = useState(
    searchParams.get("new") === "1",
  );
  const [isLookupOpen, setIsLookupOpen] = useState(false);

  useEffect(() => {
    let cancelled = false;
    async function load() {
      try {
        setLoading(true);
        setError("");
        const list = await invoke<FindingRecord[]>("list_findings");
        if (!cancelled) setFindings(list);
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

  const filteredFindings = useMemo(() => {
    const query = search.trim().toLowerCase();
    const result = findings.filter((finding) => {
      const matchesSearch =
        !query ||
        finding.title.toLowerCase().includes(query) ||
        finding.target.toLowerCase().includes(query) ||
        finding.project.toLowerCase().includes(query) ||
        finding.id.toLowerCase().includes(query) ||
        finding.cve_ids.toLowerCase().includes(query) ||
        finding.cwe_ids.toLowerCase().includes(query);
      const matchesSeverity =
        severityFilter === "All severities" ||
        finding.severity === severityFilter;
      const matchesStatus =
        statusFilter === "All statuses" || finding.status === statusFilter;
      return matchesSearch && matchesSeverity && matchesStatus;
    });

    return [...result].sort((a, b) => {
      if (sortBy === "severity") {
        return severityOrder[a.severity] - severityOrder[b.severity];
      }
      if (sortBy === "title") {
        return a.title.localeCompare(b.title);
      }
      return b.updated_at.localeCompare(a.updated_at);
    });
  }, [findings, search, severityFilter, statusFilter, sortBy]);

  const totalPages = Math.max(1, Math.ceil(filteredFindings.length / PAGE_SIZE));
  const safePage = Math.min(page, totalPages);
  const pageItems = filteredFindings.slice(
    (safePage - 1) * PAGE_SIZE,
    safePage * PAGE_SIZE,
  );

  function closeModal() {
    setIsModalOpen(false);
    if (searchParams.has("new")) {
      setSearchParams({});
    }
  }

  function handleCreated(finding: FindingRecord) {
    setFindings((current) => [finding, ...current]);
    setPage(1);
    closeModal();
  }

  return (
    <div className="page findings-page">
      <div className="page-header">
        <div>
          <h1>Findings</h1>
          <p>Security vulnerabilities discovered during assessments.</p>
        </div>

        <div style={{ display: "flex", gap: "10px" }}>
          <button
            className="secondary-button"
            type="button"
            onClick={() => setIsLookupOpen(true)}
          >
            CVE Lookup
          </button>

          <button
            className="primary-button"
            type="button"
            onClick={() => setIsModalOpen(true)}
          >
            <span>+</span>
            New Finding
          </button>
        </div>
      </div>

      <section className="card findings-card">
        <div className="findings-toolbar">
          <div className="search-wrapper">
            <span className="search-icon" aria-hidden="true">
              &#8981;
            </span>
            <input
              type="text"
              value={search}
              onChange={(event) => {
                setSearch(event.target.value);
                setPage(1);
              }}
              placeholder="Search findings..."
              aria-label="Search findings"
            />
          </div>

          <div className="finding-filters">
            <select
              value={severityFilter}
              onChange={(event) => {
                setSeverityFilter(
                  event.target.value as "All severities" | FindingSeverity,
                );
                setPage(1);
              }}
              aria-label="Filter by severity"
            >
              {severityOptions.map((severity) => (
                <option key={severity} value={severity}>
                  {severity}
                </option>
              ))}
            </select>

            <select
              value={statusFilter}
              onChange={(event) => {
                setStatusFilter(
                  event.target.value as "All statuses" | FindingStatus,
                );
                setPage(1);
              }}
              aria-label="Filter by status"
            >
              {statusOptions.map((status) => (
                <option key={status} value={status}>
                  {status}
                </option>
              ))}
            </select>

            <select
              value={sortBy}
              onChange={(event) =>
                setSortBy(
                  event.target.value as "severity" | "title" | "recent",
                )
              }
              aria-label="Sort findings"
            >
              <option value="severity">Severity</option>
              <option value="recent">Recently updated</option>
              <option value="title">Title</option>
            </select>
          </div>
        </div>

        {error && (
          <div className="new-scan-error" role="alert" style={{ margin: "16px 18px" }}>
            {error}
          </div>
        )}

        <div className="findings-table-wrapper">
          <table className="findings-table">
            <thead>
              <tr>
                <th>Finding</th>
                <th>Severity</th>
                <th>Target</th>
                <th>Project</th>
                <th>Status</th>
                <th>Discovered</th>
                <th />
              </tr>
            </thead>

            <tbody>
              {loading ? (
                <tr>
                  <td colSpan={7}>
                    <div className="empty-state">
                      <strong>Loading findings...</strong>
                    </div>
                  </td>
                </tr>
              ) : (
                pageItems.map((finding) => (
                  <tr
                    key={finding.id}
                    onDoubleClick={() => navigate(`/findings/${finding.id}`)}
                  >
                    <td>
                      <div className="finding-name-cell">
                        <FindingIcon severity={finding.severity} />
                        <div className="finding-name-content">
                          <span className="finding-name">{finding.title}</span>
                          <span className="finding-id">{finding.id}</span>
                        </div>
                      </div>
                    </td>
                    <td>
                      <SeverityBadge severity={finding.severity} />
                    </td>
                    <td>
                      <span className="finding-target">
                        {finding.target || "—"}
                      </span>
                    </td>
                    <td>
                      <span className="finding-project">{finding.project}</span>
                    </td>
                    <td>
                      <StatusIndicator status={finding.status} />
                    </td>
                    <td>
                      <span className="finding-discovered">
                        {formatShortDate(finding.discovered_at)}
                      </span>
                    </td>
                    <td>
                      <button
                        className="table-action"
                        type="button"
                        aria-label={`Open ${finding.title}`}
                        onClick={() => navigate(`/findings/${finding.id}`)}
                      >
                        &#8594;
                      </button>
                    </td>
                  </tr>
                ))
              )}

              {!loading && filteredFindings.length === 0 && (
                <tr>
                  <td colSpan={7}>
                    <div className="empty-state">
                      <div className="empty-state-icon">&#8981;</div>
                      <strong>No findings found</strong>
                      <span>
                        {findings.length === 0
                          ? "Record your first security finding."
                          : "Try changing your search or filters."}
                      </span>
                    </div>
                  </td>
                </tr>
              )}
            </tbody>
          </table>
        </div>

        <div className="findings-footer">
          <span>
            Showing {filteredFindings.length} of {findings.length} findings
          </span>

          <div className="pagination">
            <button
              type="button"
              disabled={safePage <= 1}
              onClick={() => setPage((p) => Math.max(1, p - 1))}
              aria-label="Previous page"
            >
              &#8592;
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
              &#8594;
            </button>
          </div>
        </div>
      </section>

      {isModalOpen && (
        <NewFindingModal
          initialTarget={searchParams.get("target") ?? ""}
          initialProject={searchParams.get("project") ?? ""}
          initialScanId={searchParams.get("scan") ?? ""}
          onClose={closeModal}
          onCreated={handleCreated}
        />
      )}

      {isLookupOpen && (
        <CveLookupModal
          onClose={() => setIsLookupOpen(false)}
          onSaved={(saved) => {
            setFindings((current) => [saved, ...current]);
            setPage(1);
            setIsLookupOpen(false);
          }}
        />
      )}
    </div>
  );
}
