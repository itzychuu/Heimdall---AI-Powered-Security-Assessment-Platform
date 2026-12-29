import { useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useSearchParams } from "react-router-dom";
import {
  Calendar,
  ExternalLink,
  Eye,
  FileText,
  Filter,
  FolderKanban,
  Plus,
  Search,
  ShieldAlert,
  Trash2,
} from "lucide-react";

import {
  formatShortDate,
  type ProjectRecord,
  type ReportRecord,
} from "../data/workspace";
import "../styles/reports.css";

function ReportStatusBadge({ status }: { status: string }) {
  const statusClass = status.toLowerCase();
  return (
    <span className={`report-status report-status-${statusClass}`}>
      <span className="report-status-dot" />
      {status}
    </span>
  );
}

export default function Reports() {
  const [searchParams, setSearchParams] = useSearchParams();

  const [reports, setReports] = useState<ReportRecord[]>([]);
  const [projects, setProjects] = useState<ProjectRecord[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");

  const [search, setSearch] = useState("");
  const [formatFilter, setFormatFilter] = useState<"all" | "html" | "md" | "tex">("all");

  const [isGenerateOpen, setIsGenerateOpen] = useState(
    searchParams.get("new") === "1",
  );
  const [reportName, setReportName] = useState("");
  const [reportProject, setReportProject] = useState(
    searchParams.get("project") ?? "All Projects",
  );
  const [reportFormat, setReportFormat] = useState<"html" | "md" | "tex">("html");
  const [generating, setGenerating] = useState(false);

  const [preview, setPreview] = useState<{
    report: ReportRecord;
    content: string;
  } | null>(null);

  useEffect(() => {
    let cancelled = false;
    async function load() {
      try {
        setLoading(true);
        setError("");
        const [reportList, projectList] = await Promise.all([
          invoke<ReportRecord[]>("list_reports"),
          invoke<ProjectRecord[]>("list_projects"),
        ]);
        if (!cancelled) {
          setReports(reportList);
          setProjects(projectList);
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

  const filteredReports = useMemo(() => {
    const query = search.trim().toLowerCase();
    return reports.filter((report) => {
      const matchesSearch =
        !query ||
        report.name.toLowerCase().includes(query) ||
        report.project.toLowerCase().includes(query);
      const matchesFormat =
        formatFilter === "all" || report.format === formatFilter;
      return matchesSearch && matchesFormat;
    });
  }, [reports, search, formatFilter]);

  const readyReports = reports.filter((r) => r.status === "Ready").length;
  const totalFindings = reports.reduce((sum, r) => sum + r.findings_count, 0);

  function closeGenerate() {
    setIsGenerateOpen(false);
    if (searchParams.has("new")) {
      setSearchParams({});
    }
  }

  async function handleGenerate(event: React.FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const trimmed = reportName.trim();
    if (!trimmed) {
      setError("Report name cannot be empty.");
      return;
    }

    setGenerating(true);
    setError("");
    try {
      const created = await invoke<ReportRecord>("generate_report", {
        name: trimmed,
        project: reportProject === "All Projects" ? null : reportProject,
        format: reportFormat,
      });
      setReports((current) => [created, ...current]);
      setReportName("");
      closeGenerate();
    } catch (err) {
      setError(String(err));
    } finally {
      setGenerating(false);
    }
  }

  async function handlePreview(report: ReportRecord) {
    setError("");
    try {
      const content = await invoke<string>("read_report_content", {
        id: report.id,
      });
      setPreview({ report, content });
    } catch (err) {
      setError(String(err));
    }
  }

  async function handleOpen(report: ReportRecord) {
    setError("");
    try {
      await invoke("open_report_file", { id: report.id });
    } catch (err) {
      setError(String(err));
    }
  }

  async function handleDelete(report: ReportRecord) {
    if (!window.confirm(`Delete report "${report.name}"?`)) {
      return;
    }
    setError("");
    try {
      await invoke<boolean>("delete_report", { id: report.id });
      setReports((current) => current.filter((item) => item.id !== report.id));
    } catch (err) {
      setError(String(err));
    }
  }

  return (
    <div className="page reports-page">
      <div className="reports-header">
        <div>
          <h1>Reports</h1>
          <p>Generate and manage security assessment reports.</p>
        </div>

        <button
          className="primary-button reports-create-button"
          type="button"
          onClick={() => setIsGenerateOpen(true)}
        >
          <Plus size={16} />
          Generate Report
        </button>
      </div>

      {error && (
        <div className="new-scan-error" role="alert">
          {error}
        </div>
      )}

      <div className="reports-summary-grid">
        <div className="card reports-summary-card">
          <div className="reports-summary-icon">
            <FileText size={19} />
          </div>
          <div>
            <span>Total Reports</span>
            <strong>{reports.length}</strong>
          </div>
        </div>

        <div className="card reports-summary-card">
          <div className="reports-summary-icon">
            <ShieldAlert size={19} />
          </div>
          <div>
            <span>Total Findings</span>
            <strong>{totalFindings}</strong>
          </div>
        </div>

        <div className="card reports-summary-card">
          <div className="reports-summary-icon">
            <FolderKanban size={19} />
          </div>
          <div>
            <span>Ready Reports</span>
            <strong>{readyReports}</strong>
          </div>
        </div>
      </div>

      <section className="card reports-card">
        <div className="reports-card-header">
          <div>
            <h2>Security Reports</h2>
            <p>
              Exported HTML (print-to-PDF ready), Markdown (.md), and LaTeX (.tex)
              reports enriched with CVE, CISA KEV, ATT&amp;CK, and mitigation data.
            </p>
          </div>
        </div>

        <div className="reports-toolbar">
          <div className="reports-search">
            <Search className="reports-search-icon" size={17} />
            <input
              type="text"
              value={search}
              onChange={(event) => setSearch(event.target.value)}
              placeholder="Search reports..."
              aria-label="Search reports"
            />
          </div>

          <div className="reports-filter">
            <Filter size={15} />
            <select
              value={formatFilter}
              onChange={(event) =>
                setFormatFilter(event.target.value as "all" | "html" | "md" | "tex")
              }
              aria-label="Filter reports by format"
            >
              <option value="all">All formats</option>
              <option value="html">HTML</option>
              <option value="md">Markdown</option>
              <option value="tex">LaTeX (.tex)</option>
            </select>
          </div>
        </div>

        <div className="reports-table-summary">
          <span>
            {filteredReports.length}{" "}
            {filteredReports.length === 1 ? "report" : "reports"}
          </span>
        </div>

        <div className="reports-table-wrapper">
          <table className="reports-table">
            <thead>
              <tr>
                <th>Report</th>
                <th>Project</th>
                <th>Findings</th>
                <th>Format</th>
                <th>Status</th>
                <th>Date</th>
                <th />
              </tr>
            </thead>

            <tbody>
              {!loading &&
                filteredReports.map((report) => (
                  <tr key={report.id}>
                    <td>
                      <div className="report-name-cell">
                        <div className="report-file-icon">
                          <FileText size={17} />
                        </div>
                        <div>
                          <strong>{report.name}</strong>
                          <span>{report.id}</span>
                        </div>
                      </div>
                    </td>

                    <td>
                      <div className="report-project-cell">
                        <FolderKanban size={15} />
                        {report.project}
                      </div>
                    </td>

                    <td>
                      <div className="report-findings-cell">
                        <ShieldAlert size={14} />
                        {report.findings_count}
                      </div>
                    </td>

                    <td>{report.format.toUpperCase()}</td>

                    <td>
                      <ReportStatusBadge status={report.status} />
                    </td>

                    <td>
                      <div className="report-date-cell">
                        <Calendar size={14} />
                        {formatShortDate(report.created_at)}
                      </div>
                    </td>

                    <td>
                      <div style={{ display: "flex", gap: "4px" }}>
                        <button
                          className="report-open-button"
                          type="button"
                          title="Preview report"
                          aria-label={`Preview ${report.name}`}
                          onClick={() => handlePreview(report)}
                        >
                          <Eye size={16} />
                        </button>
                        <button
                          className="report-open-button"
                          type="button"
                          title="Open report file"
                          aria-label={`Open ${report.name}`}
                          onClick={() => handleOpen(report)}
                        >
                          <ExternalLink size={16} />
                        </button>
                        <button
                          className="report-open-button"
                          type="button"
                          title="Delete report"
                          aria-label={`Delete ${report.name}`}
                          onClick={() => handleDelete(report)}
                        >
                          <Trash2 size={16} />
                        </button>
                      </div>
                    </td>
                  </tr>
                ))}
            </tbody>
          </table>
        </div>

        {loading && (
          <div className="reports-empty-state">
            <h3>Loading reports...</h3>
          </div>
        )}

        {!loading && filteredReports.length === 0 && (
          <div className="reports-empty-state">
            <div className="reports-empty-icon">
              <Search size={22} />
            </div>
            <h3>No reports found</h3>
            <p>
              {reports.length === 0
                ? "Generate your first security report to export findings and mitigations."
                : "Try changing your search or format filter."}
            </p>
          </div>
        )}
      </section>

      {isGenerateOpen && (
        <div
          className="modal-overlay"
          role="presentation"
          onMouseDown={(event) => {
            if (event.target === event.currentTarget && !generating) {
              closeGenerate();
            }
          }}
        >
          <div
            className="modal"
            role="dialog"
            aria-modal="true"
            aria-labelledby="gen-report-title"
          >
            <div className="modal-header">
              <div>
                <h2 id="gen-report-title">Generate Report</h2>
                <p>Export findings with mapped CVEs, KEV, ATT&amp;CK, and mitigations.</p>
              </div>
              <button
                type="button"
                className="modal-close"
                onClick={closeGenerate}
                disabled={generating}
                aria-label="Close"
              >
                ×
              </button>
            </div>

            <form onSubmit={handleGenerate}>
              <div className="modal-body">
                <div className="form-field">
                  <label htmlFor="report-name">
                    Report Name <span className="required">*</span>
                  </label>
                  <input
                    id="report-name"
                    type="text"
                    value={reportName}
                    onChange={(event) => setReportName(event.target.value)}
                    placeholder="e.g. Q4 Security Assessment Report"
                    autoFocus
                    disabled={generating}
                  />
                </div>

                <div className="form-row">
                  <div className="form-field">
                    <label htmlFor="report-project">Scope</label>
                    <select
                      id="report-project"
                      value={reportProject}
                      onChange={(event) => setReportProject(event.target.value)}
                      disabled={generating}
                    >
                      <option value="All Projects">All Projects</option>
                      {projects.map((p) => (
                        <option key={p.id} value={p.name}>
                          {p.name}
                        </option>
                      ))}
                    </select>
                  </div>

                  <div className="form-field">
                    <label htmlFor="report-format">Format</label>
                    <select
                      id="report-format"
                      value={reportFormat}
                      onChange={(event) =>
                        setReportFormat(event.target.value as "html" | "md" | "tex")
                      }
                      disabled={generating}
                    >
                      <option value="html">HTML (Print to PDF)</option>
                      <option value="md">Markdown (.md)</option>
                      <option value="tex">LaTeX (.tex)</option>
                    </select>
                  </div>
                </div>
              </div>

              <div className="modal-footer">
                <button
                  type="button"
                  className="secondary-button"
                  onClick={closeGenerate}
                  disabled={generating}
                >
                  Cancel
                </button>
                <button
                  type="submit"
                  className="primary-button"
                  disabled={generating || !reportName.trim()}
                >
                  {generating ? "Generating..." : "Generate Report"}
                </button>
              </div>
            </form>
          </div>
        </div>
      )}

      {preview && (
        <div
          className="modal-overlay"
          role="presentation"
          onMouseDown={(event) => {
            if (event.target === event.currentTarget) {
              setPreview(null);
            }
          }}
        >
          <div
            className="modal"
            style={{ width: "min(920px, 95vw)" }}
            role="dialog"
            aria-modal="true"
            aria-labelledby="preview-report-title"
          >
            <div className="modal-header">
              <div>
                <h2 id="preview-report-title">{preview.report.name}</h2>
                <p>
                  {preview.report.project} · {preview.report.format.toUpperCase()}
                </p>
              </div>
              <button
                type="button"
                className="modal-close"
                onClick={() => setPreview(null)}
                aria-label="Close"
              >
                ×
              </button>
            </div>

            <div className="modal-body">
              {preview.report.format === "html" ? (
                <iframe
                  title={preview.report.name}
                  srcDoc={preview.content}
                  sandbox=""
                  style={{
                    width: "100%",
                    height: "62vh",
                    border: "1px solid #2b2925",
                    borderRadius: "6px",
                    background: "#0a0a09",
                  }}
                />
              ) : (
                <pre
                  style={{
                    maxHeight: "62vh",
                    overflow: "auto",
                    margin: 0,
                    padding: "14px",
                    border: "1px solid #2b2925",
                    borderRadius: "6px",
                    background: "#0a0a09",
                    color: "#f1ede4",
                    fontSize: "12px",
                    whiteSpace: "pre-wrap",
                  }}
                >
                  {preview.content}
                </pre>
              )}
            </div>

            <div className="modal-footer">
              <button
                type="button"
                className="secondary-button"
                onClick={() => handleOpen(preview.report)}
              >
                <ExternalLink size={14} /> Open File
              </button>
              <button
                type="button"
                className="primary-button"
                onClick={() => setPreview(null)}
              >
                Close
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
