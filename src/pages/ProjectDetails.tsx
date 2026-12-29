import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Link, useNavigate, useParams } from "react-router-dom";

import type { ProjectStatus } from "../data/projects";
import {
  formatShortDate,
  type BackendScanResult,
  type FindingRecord,
  type ProjectRecord,
  type TargetRecord,
} from "../data/workspace";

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
  const [loading, setLoading] = useState(true);
  const [activeTab, setActiveTab] = useState<ProjectTab>("Overview");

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
        const [proj, allTargets, allScans, allFindings] = await Promise.all([
          invoke<ProjectRecord | null>("get_project", { id }),
          invoke<TargetRecord[]>("list_targets"),
          invoke<BackendScanResult[]>("list_scans"),
          invoke<FindingRecord[]>("list_findings"),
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
            <Link className="primary-button" to="/targets">
              Manage Targets
            </Link>
          </div>
          <div className="project-list">
            {targets.length === 0 ? (
              <p>No targets assigned to this project.</p>
            ) : (
              targets.map((item) => (
                <div className="project-list-item" key={item.id}>
                  <div className="project-list-icon">◉</div>
                  <div className="project-list-content">
                    <strong>{item.name}</strong>
                    <span>{item.target_type}</span>
                  </div>
                  <button
                    type="button"
                    className="row-action"
                    onClick={() => navigate(`/targets/${item.id}`)}
                  >
                    →
                  </button>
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
            <button
              type="button"
              className="primary-button"
              onClick={() => navigate(newScanUrl)}
            >
              + New Scan
            </button>
          </div>
          <div className="scan-list">
            {scans.length === 0 ? (
              <p>No scans recorded for this project.</p>
            ) : (
              scans.map((scan) => (
                <div className="scan-list-item" key={scan.scan_id}>
                  <div className="scan-icon">⌁</div>
                  <div className="scan-info">
                    <strong>{scan.name}</strong>
                    <span>{scan.target}</span>
                  </div>
                  <span
                    className={`scan-status scan-status-${scan.status.toLowerCase()}`}
                  >
                    {scan.status}
                  </span>
                  <button
                    type="button"
                    className="row-action"
                    onClick={() => navigate(`/scans/${scan.scan_id}`)}
                  >
                    →
                  </button>
                </div>
              ))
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
              <p>View generated reports for your workspace.</p>
            </div>
            <Link
              className="primary-button"
              to={`/reports?new=1&project=${encodeURIComponent(project.name)}`}
            >
              Generate Report
            </Link>
          </div>
          <p>No reports have been generated for {project.name} yet.</p>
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
    </div>
  );
}
