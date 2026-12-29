import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useNavigate, useParams } from "react-router-dom";

import type { TargetStatus } from "../types/target";
import type {
  BackendScanResult,
  FindingRecord,
  TargetRecord,
} from "../data/workspace";

function TargetIcon({ type }: { type: TargetRecord["target_type"] }) {
  return (
    <div className="target-detail-icon" aria-hidden="true">
      {type === "Web Application" && "◈"}
      {type === "API" && "⌁"}
      {type === "Network" && "◎"}
      {type === "Host" && "◇"}
    </div>
  );
}

export default function TargetDetails() {
  const navigate = useNavigate();
  const { targetId } = useParams();

  const [target, setTarget] = useState<TargetRecord | null>(null);
  const [scans, setScans] = useState<BackendScanResult[]>([]);
  const [findings, setFindings] = useState<FindingRecord[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [updatingStatus, setUpdatingStatus] = useState(false);

  useEffect(() => {
    if (!targetId) {
      setTarget(null);
      setLoading(false);
      return;
    }

    let cancelled = false;
    async function load() {
      try {
        setLoading(true);
        setError("");
        const [loaded, allScans, allFindings] = await Promise.all([
          invoke<TargetRecord | null>("get_target", { id: targetId }),
          invoke<BackendScanResult[]>("list_scans"),
          invoke<FindingRecord[]>("list_findings"),
        ]);
        if (cancelled) return;
        setTarget(loaded);
        if (loaded) {
          setScans(allScans.filter((s) => s.target === loaded.name).reverse());
          setFindings(allFindings.filter((f) => f.target === loaded.name));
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
  }, [targetId]);

  async function handleStatusChange(nextStatus: TargetStatus) {
    if (!target) return;
    setUpdatingStatus(true);
    setError("");
    try {
      const updated = await invoke<TargetRecord>("save_target", {
        target: { ...target, status: nextStatus },
      });
      setTarget(updated);
    } catch (err) {
      setError(String(err));
    } finally {
      setUpdatingStatus(false);
    }
  }

  async function handleDelete() {
    if (!target) return;
    if (!window.confirm(`Delete target "${target.name}"?`)) {
      return;
    }
    try {
      await invoke<boolean>("delete_target", { id: target.id });
      navigate("/projects");
    } catch (err) {
      setError(String(err));
    }
  }

  if (loading) {
    return (
      <div className="page target-details-page">
        <button
          className="back-button"
          type="button"
          onClick={() => navigate("/projects")}
        >
          ← Back to Projects
        </button>
        <section className="card target-not-found">
          <h2>Loading target...</h2>
        </section>
      </div>
    );
  }

  if (!target) {
    return (
      <div className="page target-details-page">
        <button
          className="back-button"
          type="button"
          onClick={() => navigate("/projects")}
        >
          ← Back to Projects
        </button>

        <section className="card target-not-found">
          <h2>Target not found</h2>
          <p>The requested target does not exist or is no longer available.</p>
          <button
            className="primary-button"
            type="button"
            onClick={() => navigate("/projects")}
          >
            Return to Projects
          </button>
        </section>
      </div>
    );
  }

  const criticalCount = findings.filter((f) => f.severity === "Critical").length;
  const newScanUrl = `/scans/new?target=${encodeURIComponent(
    target.name,
  )}&project=${encodeURIComponent(target.project)}`;

  return (
    <div className="page target-details-page">
      <button
        className="back-button"
        type="button"
        onClick={() => navigate("/projects")}
      >
        ← Back to Projects
      </button>

      <div className="page-header target-details-header">
        <div className="target-details-heading">
          <div className="target-heading-row">
            <TargetIcon type={target.target_type} />
            <div>
              <div className="target-title-row">
                <h1>{target.name}</h1>
                <span
                  className={`target-status target-status-${target.status.toLowerCase()}`}
                >
                  <span className="target-status-dot" />
                  {target.status}
                </span>
              </div>
              <p>
                {target.target_type} · {target.project}
              </p>
            </div>
          </div>
        </div>

        <div style={{ display: "flex", gap: "10px", alignItems: "center" }}>
          <select
            className="filter-select"
            value={target.status}
            disabled={updatingStatus}
            onChange={(event) =>
              handleStatusChange(event.target.value as TargetStatus)
            }
            aria-label="Update target status"
          >
            <option value="Active">Active</option>
            <option value="Paused">Paused</option>
            <option value="Inactive">Inactive</option>
          </select>

          <button
            className="secondary-button danger-button"
            type="button"
            onClick={handleDelete}
          >
            Delete
          </button>

          <button
            className="primary-button"
            type="button"
            onClick={() => navigate(newScanUrl)}
          >
            + New Scan
          </button>
        </div>
      </div>

      {error && (
        <div className="new-scan-error" role="alert" style={{ marginBottom: "16px" }}>
          {error}
        </div>
      )}

      <div className="target-metric-grid">
        <div className="card target-metric-card">
          <span className="target-metric-label">Findings</span>
          <strong>{findings.length}</strong>
          <span className="target-metric-description">Discovered findings</span>
        </div>

        <div className="card target-metric-card">
          <span className="target-metric-label">Critical</span>
          <strong className="target-metric-danger">{criticalCount}</strong>
          <span className="target-metric-description">Require attention</span>
        </div>

        <div className="card target-metric-card">
          <span className="target-metric-label">Scans</span>
          <strong>{scans.length}</strong>
          <span className="target-metric-description">Total assessments</span>
        </div>

        <div className="card target-metric-card">
          <span className="target-metric-label">Last Scanned</span>
          <strong className="target-metric-text">{target.last_scanned}</strong>
          <span className="target-metric-description">Most recent assessment</span>
        </div>
      </div>

      <div className="target-details-grid">
        <section className="card">
          <div className="section-header">
            <div>
              <h2>Target Information</h2>
              <p>Configuration and identification details.</p>
            </div>
          </div>

          <div className="target-information-grid">
            <div className="target-information-item">
              <span>Target ID</span>
              <strong>{target.id}</strong>
            </div>
            <div className="target-information-item">
              <span>Target Type</span>
              <strong>{target.target_type}</strong>
            </div>
            <div className="target-information-item">
              <span>Project</span>
              <strong>{target.project}</strong>
            </div>
            <div className="target-information-item">
              <span>Status</span>
              <strong>{target.status}</strong>
            </div>
            <div className="target-information-item">
              <span>Last Scanned</span>
              <strong>{target.last_scanned}</strong>
            </div>
            <div className="target-information-item">
              <span>Critical Findings</span>
              <strong className="target-metric-danger">{criticalCount}</strong>
            </div>
          </div>
        </section>

        <section className="card">
          <div className="section-header">
            <div>
              <h2>Security Overview</h2>
              <p>Current security posture for this target.</p>
            </div>
          </div>

          <div className="security-overview">
            <div className="security-overview-row">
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
                      : Math.min(Math.max(findings.length * 10, 10), 100)
                  }%`,
                }}
              />
            </div>
            <div className="security-overview-row">
              <span>Critical Findings</span>
              <strong className="target-metric-danger">{criticalCount}</strong>
            </div>
            {criticalCount > 0 && (
              <div className="security-warning">
                <span className="security-warning-icon">!</span>
                <div>
                  <strong>Attention required</strong>
                  <p>
                    Review critical findings before beginning additional
                    assessments.
                  </p>
                </div>
              </div>
            )}
          </div>
        </section>
      </div>

      <section className="card target-scans-card">
        <div className="section-header">
          <div>
            <h2>Recent Scans</h2>
            <p>Latest security assessments for this target.</p>
          </div>
          <button
            className="section-link"
            type="button"
            onClick={() => navigate("/projects")}
          >
            View projects →
          </button>
        </div>

        <div className="target-scan-list">
          {scans.length === 0 ? (
            <p>No scans recorded for this target yet.</p>
          ) : (
            scans.map((scan) => {
              const progress = scan.status === "Completed" ? 100 : 0;
              return (
                <div className="target-scan-item" key={scan.scan_id}>
                  <div className="target-scan-icon">◈</div>
                  <div className="target-scan-info">
                    <strong>{scan.name}</strong>
                    <span>{scan.tool_id}</span>
                  </div>
                  <div className="target-scan-progress-wrapper">
                    <div className="target-scan-progress">
                      <div
                        className="target-scan-progress-bar"
                        style={{ width: `${progress}%` }}
                      />
                    </div>
                    <span>{progress}%</span>
                  </div>
                  <div
                    className={`target-scan-status ${
                      scan.status === "Running" ? "running" : "completed"
                    }`}
                  >
                    <span className="target-status-dot" />
                    {scan.status}
                  </div>
                  <button
                    className="table-action"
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
    </div>
  );
}
