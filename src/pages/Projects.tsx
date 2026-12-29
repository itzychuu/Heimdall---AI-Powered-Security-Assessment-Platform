import { useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useNavigate } from "react-router-dom";

import type { ProjectStatus } from "../data/projects";
import {
  formatShortDate,
  type BackendScanResult,
  type FindingRecord,
  type ProjectAppType,
  type ProjectRecord,
  type TargetRecord,
} from "../data/workspace";

const APP_TYPE_LABELS: Record<ProjectAppType, string> = {
  web_app: "Web App (URL)",
  github_repo: "GitHub Repo (URL)",
  local_path: "Local Codebase (Path)",
};

const PAGE_SIZE = 10;

interface CreateProjectModalProps {
  onClose: () => void;
  onCreated: (project: ProjectRecord) => void;
}

function CreateProjectModal({
  onClose,
  onCreated,
}: CreateProjectModalProps) {
  const [name, setName] = useState("");
  const [appType, setAppType] = useState<ProjectAppType>("web_app");
  const [sourceValue, setSourceValue] = useState("");
  const [description, setDescription] = useState("");
  const [status, setStatus] = useState<ProjectStatus>("Active");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");

  async function handleBrowseFolder() {
    try {
      const picked = await invoke<string | null>("pick_workspace_folder");
      if (picked) setSourceValue(picked);
    } catch (err) {
      setError(String(err));
    }
  }

  async function handleSubmit(event: React.FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const trimmedName = name.trim();
    if (!trimmedName) {
      setError("Project name is required.");
      return;
    }

    setSaving(true);
    setError("");
    try {
      const saved = await invoke<ProjectRecord>("save_project", {
        project: {
          id: 0,
          name: trimmedName,
          description: description.trim(),
          status,
          app_type: appType,
          source_value: sourceValue.trim(),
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
        aria-labelledby="new-project-title"
      >
        <div className="modal-header">
          <div>
            <h2 id="new-project-title">New Project</h2>
            <p>Create a workspace to organize targets, scans, and findings.</p>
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
              <label htmlFor="project-name">
                Project Name <span className="required">*</span>
              </label>
              <input
                id="project-name"
                type="text"
                value={name}
                onChange={(event) => {
                  setName(event.target.value);
                  if (error) setError("");
                }}
                placeholder="e.g. Web App Assessment"
                autoFocus
                disabled={saving}
              />
            </div>

            <div className="form-field">
              <label htmlFor="project-app-type">Application Type</label>
              <select
                id="project-app-type"
                value={appType}
                onChange={(event) => {
                  setAppType(event.target.value as ProjectAppType);
                  setSourceValue("");
                }}
                disabled={saving}
              >
                <option value="web_app">Web App (URL)</option>
                <option value="github_repo">GitHub Repo (URL)</option>
                <option value="local_path">Local Codebase (Path)</option>
              </select>
            </div>

            <div className="form-field">
              <label htmlFor="project-source-value">
                {appType === "web_app"
                  ? "Application URL"
                  : appType === "github_repo"
                    ? "GitHub Repository URL"
                    : "Local Repository Path"}
              </label>
              <div style={{ display: "flex", gap: "8px" }}>
                <input
                  id="project-source-value"
                  type="text"
                  value={sourceValue}
                  onChange={(event) => setSourceValue(event.target.value)}
                  placeholder={
                    appType === "web_app"
                      ? "https://example.com"
                      : appType === "github_repo"
                        ? "https://github.com/org/repo.git"
                        : "D:\\path\\to\\repo"
                  }
                  disabled={saving}
                  style={{ flex: 1 }}
                />
                {appType === "local_path" && (
                  <button
                    type="button"
                    className="secondary-button"
                    onClick={handleBrowseFolder}
                    disabled={saving}
                  >
                    Browse
                  </button>
                )}
              </div>
            </div>

            <div className="form-field">
              <label htmlFor="project-description">Description</label>
              <textarea
                id="project-description"
                value={description}
                onChange={(event) => setDescription(event.target.value)}
                placeholder="Scope or assessment objective"
                disabled={saving}
              />
            </div>

            <div className="form-field">
              <label htmlFor="project-status">Status</label>
              <select
                id="project-status"
                value={status}
                onChange={(event) =>
                  setStatus(event.target.value as ProjectStatus)
                }
                disabled={saving}
              >
                <option value="Active">Active</option>
                <option value="Paused">Paused</option>
                <option value="Completed">Completed</option>
              </select>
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
              disabled={saving || !name.trim()}
            >
              {saving ? "Creating..." : "Create Project"}
            </button>
          </div>
        </form>
      </div>
    </div>
  );
}

export default function Projects() {
  const navigate = useNavigate();

  const [projects, setProjects] = useState<ProjectRecord[]>([]);
  const [targets, setTargets] = useState<TargetRecord[]>([]);
  const [scans, setScans] = useState<BackendScanResult[]>([]);
  const [findings, setFindings] = useState<FindingRecord[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");

  const [searchQuery, setSearchQuery] = useState("");
  const [statusFilter, setStatusFilter] = useState<"All" | ProjectStatus>("All");
  const [page, setPage] = useState(1);
  const [isNewOpen, setIsNewOpen] = useState(false);

  async function loadAll() {
    try {
      setLoading(true);
      setError("");
      const [projList, targetList, scanList, findingList] = await Promise.all([
        invoke<ProjectRecord[]>("list_projects"),
        invoke<TargetRecord[]>("list_targets"),
        invoke<BackendScanResult[]>("list_scans"),
        invoke<FindingRecord[]>("list_findings"),
      ]);
      setProjects(projList);
      setTargets(targetList);
      setScans(scanList);
      setFindings(findingList);
    } catch (err) {
      setError(String(err));
    } finally {
      setLoading(false);
    }
  }

  useEffect(() => {
    loadAll();
  }, []);

  const enriched = useMemo(() => {
    return projects.map((project) => {
      const targetCount = targets.filter(
        (t) => t.project === project.name,
      ).length;
      const scanCount = scans.filter((s) => s.project === project.name).length;
      const projectFindings = findings.filter(
        (f) => f.project === project.name,
      );
      const criticalCount = projectFindings.filter(
        (f) => f.severity === "Critical",
      ).length;
      return {
        ...project,
        targetsCount: targetCount,
        scansCount: scanCount,
        findingsCount: projectFindings.length,
        criticalCount,
      };
    });
  }, [projects, targets, scans, findings]);

  const filteredProjects = useMemo(() => {
    const query = searchQuery.trim().toLowerCase();
    return enriched.filter((project) => {
      const matchesSearch =
        query.length === 0 ||
        project.name.toLowerCase().includes(query) ||
        project.description.toLowerCase().includes(query);
      const matchesStatus =
        statusFilter === "All" || project.status === statusFilter;
      return matchesSearch && matchesStatus;
    });
  }, [enriched, searchQuery, statusFilter]);

  const totalPages = Math.max(1, Math.ceil(filteredProjects.length / PAGE_SIZE));
  const safePage = Math.min(page, totalPages);
  const pageItems = filteredProjects.slice(
    (safePage - 1) * PAGE_SIZE,
    safePage * PAGE_SIZE,
  );

  function handleCreated(project: ProjectRecord) {
    setProjects((current) => [project, ...current]);
    setPage(1);
    setIsNewOpen(false);
  }

  return (
    <div className="page projects-page">
      <div className="projects-header">
        <div>
          <h1>Projects</h1>
          <p>Manage your security assessment projects.</p>
        </div>

        <button
          className="primary-button"
          type="button"
          onClick={() => setIsNewOpen(true)}
        >
          <span className="button-icon">+</span>
          New Project
        </button>
      </div>

      <section className="card projects-card">
        <div className="projects-toolbar">
          <div className="search-field">
            <span className="search-icon" aria-hidden="true">
              ⌕
            </span>

            <input
              type="search"
              placeholder="Search projects..."
              value={searchQuery}
              onChange={(event) => {
                setSearchQuery(event.target.value);
                setPage(1);
              }}
              aria-label="Search projects"
            />
          </div>

          <select
            className="filter-select"
            value={statusFilter}
            onChange={(event) => {
              setStatusFilter(event.target.value as "All" | ProjectStatus);
              setPage(1);
            }}
            aria-label="Filter projects by status"
          >
            <option value="All">All projects</option>
            <option value="Active">Active</option>
            <option value="Paused">Paused</option>
            <option value="Completed">Completed</option>
          </select>
        </div>

        {error && (
          <div className="new-scan-error" role="alert" style={{ margin: "16px 18px" }}>
            {error}
          </div>
        )}

        <div className="projects-table-wrapper">
          <table className="projects-table">
            <thead>
              <tr>
                <th>Project</th>
                <th>Targets</th>
                <th>Scans</th>
                <th>Findings</th>
                <th>Critical</th>
                <th>Status</th>
                <th>Last Activity</th>
                <th aria-label="Actions"></th>
              </tr>
            </thead>

            <tbody>
              {loading ? (
                <tr>
                  <td colSpan={8}>
                    <div className="projects-empty-state">
                      <h3>Loading projects...</h3>
                    </div>
                  </td>
                </tr>
              ) : (
                pageItems.map((project) => (
                  <tr
                    key={project.id}
                    onDoubleClick={() => navigate(`/projects/${project.id}`)}
                    className="project-row"
                  >
                    <td>
                      <div className="project-name-cell">
                        <div className="project-icon" aria-hidden="true">
                          ◈
                        </div>
                        <div>
                          <div className="project-name">{project.name}</div>
                          <div className="project-description">
                            {APP_TYPE_LABELS[project.app_type] ?? "Web App"}
                            {project.source_value ? ` · ${project.source_value}` : ""}
                            {project.description ? ` — ${project.description}` : ""}
                          </div>
                        </div>
                      </div>
                    </td>

                    <td>
                      <span className="table-number">{project.targetsCount}</span>
                    </td>
                    <td>
                      <span className="table-number">{project.scansCount}</span>
                    </td>
                    <td>
                      <span className="table-number">{project.findingsCount}</span>
                    </td>
                    <td>
                      <span
                        className={
                          project.criticalCount > 0
                            ? "critical-count has-critical"
                            : "critical-count"
                        }
                      >
                        {project.criticalCount}
                      </span>
                    </td>
                    <td>
                      <span
                        className={`project-status project-status-${project.status.toLowerCase()}`}
                      >
                        <span className="status-dot" />
                        {project.status}
                      </span>
                    </td>
                    <td>
                      <span className="last-activity">
                        {formatShortDate(project.updated_at)}
                      </span>
                    </td>
                    <td>
                      <button
                        className="row-action"
                        type="button"
                        aria-label={`Open ${project.name}`}
                        onClick={() => navigate(`/projects/${project.id}`)}
                      >
                        →
                      </button>
                    </td>
                  </tr>
                ))
              )}
            </tbody>
          </table>

          {!loading && filteredProjects.length === 0 && (
            <div className="projects-empty-state">
              <div className="empty-icon">⌕</div>
              <h3>No projects found</h3>
              <p>
                {projects.length === 0
                  ? "Create your first project to start organizing assessments."
                  : "Try changing your search or status filter."}
              </p>
            </div>
          )}
        </div>

        <div className="projects-footer">
          <span>
            Showing <strong>{filteredProjects.length}</strong> of{" "}
            <strong>{projects.length}</strong> projects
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

            <button type="button" className="pagination-active" aria-current="page">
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

      {isNewOpen && (
        <CreateProjectModal
          onClose={() => setIsNewOpen(false)}
          onCreated={handleCreated}
        />
      )}
    </div>
  );
}
