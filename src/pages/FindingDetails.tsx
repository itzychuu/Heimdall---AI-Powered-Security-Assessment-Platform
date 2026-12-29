import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Link, useNavigate, useParams } from "react-router-dom";

import type { FindingSeverity, FindingStatus } from "../types/finding";
import {
  formatMitigationsText,
  formatShortDate,
  type CveMappingResult,
  type FindingRecord,
  type VerificationOutcome,
  type VerificationProposal,
} from "../data/workspace";
import CveMappingCard from "../components/ui/CveMappingCard";
import "../styles/finding-details.css";

function SeverityBadge({ severity }: { severity: string }) {
  return (
    <span
      className={`finding-detail-severity finding-detail-severity-${severity.toLowerCase()}`}
    >
      {severity}
    </span>
  );
}

function StatusIndicator({ status }: { status: string }) {
  const statusClass = status.toLowerCase().replace(/\s+/g, "-");
  return (
    <span
      className={`finding-detail-status finding-detail-status-${statusClass}`}
    >
      <span className="finding-detail-status-dot" />
      {status}
    </span>
  );
}

export default function FindingDetails() {
  const { findingId } = useParams();
  const navigate = useNavigate();

  const [finding, setFinding] = useState<FindingRecord | null>(null);
  const [intelligence, setIntelligence] = useState<CveMappingResult[]>([]);
  const [proposals, setProposals] = useState<VerificationProposal[]>([]);
  const [proposing, setProposing] = useState(false);
  const [runningProposalId, setRunningProposalId] = useState<string | null>(null);
  const [verificationOutcome, setVerificationOutcome] =
    useState<VerificationOutcome | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [updating, setUpdating] = useState(false);

  useEffect(() => {
    if (!findingId) {
      setFinding(null);
      setLoading(false);
      return;
    }

    let cancelled = false;
    async function load() {
      try {
        setLoading(true);
        setError("");
        const [loaded, mapped] = await Promise.all([
          invoke<FindingRecord | null>("get_finding", { id: findingId }),
          invoke<CveMappingResult[]>("map_finding_intelligence", {
            findingId,
          }).catch(() => [] as CveMappingResult[]),
        ]);
        if (!cancelled) {
          setFinding(loaded);
          setIntelligence(mapped);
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
  }, [findingId]);

  async function handleUpdate(
    patch: Partial<Pick<FindingRecord, "status" | "severity" | "remediation">>,
  ) {
    if (!finding) return;
    setUpdating(true);
    setError("");
    try {
      const updated = await invoke<FindingRecord>("save_finding", {
        finding: { ...finding, ...patch },
      });
      setFinding(updated);
    } catch (err) {
      setError(String(err));
    } finally {
      setUpdating(false);
    }
  }

  async function handleDelete() {
    if (!finding) return;
    if (!window.confirm(`Delete finding "${finding.title}"?`)) {
      return;
    }
    try {
      await invoke<boolean>("delete_finding", { id: finding.id });
      navigate("/findings");
    } catch (err) {
      setError(String(err));
    }
  }

  async function handleSuggestChecks() {
    if (!finding) return;
    setProposing(true);
    setError("");
    setVerificationOutcome(null);
    try {
      const list = await invoke<VerificationProposal[]>(
        "propose_verification_checks",
        { findingId: finding.id },
      );
      setProposals(list);
    } catch (err) {
      setError(String(err));
    } finally {
      setProposing(false);
    }
  }

  async function handleRunProposal(proposal: VerificationProposal) {
    if (!finding) return;
    setRunningProposalId(proposal.proposal_id);
    setError("");
    setVerificationOutcome(null);
    try {
      const outcome = await invoke<VerificationOutcome>(
        "run_verification_check",
        {
          findingId: finding.id,
          proposal,
          appendEvidence: true,
        },
      );
      setVerificationOutcome(outcome);
      const refreshed = await invoke<FindingRecord | null>("get_finding", {
        id: finding.id,
      });
      if (refreshed) setFinding(refreshed);
    } catch (err) {
      setError(String(err));
    } finally {
      setRunningProposalId(null);
    }
  }

  if (loading) {
    return (
      <div className="page finding-details-page">
        <button
          className="finding-back-button"
          type="button"
          onClick={() => navigate("/findings")}
        >
          &larr; Back to Findings
        </button>
        <section className="card finding-not-found">
          <h2>Loading finding...</h2>
        </section>
      </div>
    );
  }

  if (!finding) {
    return (
      <div className="page finding-details-page">
        <button
          className="finding-back-button"
          type="button"
          onClick={() => navigate("/findings")}
        >
          &larr; Back to Findings
        </button>

        <section className="card finding-not-found">
          <div className="finding-not-found-icon" aria-hidden="true">
            ?
          </div>
          <h1>Finding not found</h1>
          <p>The requested security finding could not be found.</p>
          <button
            className="primary-button"
            type="button"
            onClick={() => navigate("/findings")}
          >
            Return to Findings
          </button>
        </section>
      </div>
    );
  }

  return (
    <div className="page finding-details-page">
      <button
        className="finding-back-button"
        type="button"
        onClick={() => navigate("/findings")}
      >
        &larr; Back to Findings
      </button>

      <div className="finding-details-header">
        <div className="finding-details-title-section">
          <div
            className={`finding-details-icon finding-icon-${finding.severity.toLowerCase()}`}
            aria-hidden="true"
          >
            ◆
          </div>

          <div>
            <div className="finding-details-title-row">
              <h1>{finding.title}</h1>
              <SeverityBadge severity={finding.severity} />
              <StatusIndicator status={finding.status} />
            </div>
            <p className="finding-details-id">{finding.id}</p>
          </div>
        </div>

        <div style={{ display: "flex", gap: "10px", alignItems: "center" }}>
          <select
            className="filter-select"
            value={finding.severity}
            disabled={updating}
            onChange={(event) =>
              handleUpdate({
                severity: event.target.value as FindingSeverity,
              })
            }
            aria-label="Update finding severity"
          >
            <option value="Critical">Critical</option>
            <option value="High">High</option>
            <option value="Medium">Medium</option>
            <option value="Low">Low</option>
            <option value="Info">Info</option>
          </select>

          <select
            className="filter-select"
            value={finding.status}
            disabled={updating}
            onChange={(event) =>
              handleUpdate({
                status: event.target.value as FindingStatus,
              })
            }
            aria-label="Update finding status"
          >
            <option value="Open">Open</option>
            <option value="In Progress">In Progress</option>
            <option value="Resolved">Resolved</option>
            <option value="Accepted">Accepted</option>
            <option value="False Positive">False Positive</option>
          </select>

          <button
            type="button"
            className="secondary-button danger-button"
            onClick={handleDelete}
            disabled={updating}
          >
            Delete
          </button>
        </div>
      </div>

      {error && (
        <div className="new-scan-error" role="alert" style={{ marginBottom: "16px" }}>
          {error}
        </div>
      )}

      <section className="card finding-overview-card">
        <div className="section-heading">
          <h2>Finding Overview</h2>
          <p>Identification and assessment details for this security finding.</p>
        </div>

        <div className="finding-overview-grid">
          <div className="finding-overview-item">
            <span>Target</span>
            <strong>{finding.target || "—"}</strong>
          </div>
          <div className="finding-overview-item">
            <span>Project</span>
            <strong>{finding.project}</strong>
          </div>
          <div className="finding-overview-item">
            <span>Scan</span>
            {finding.scan_id ? (
              <Link to={`/scans/${finding.scan_id}`}>{finding.scan_id}</Link>
            ) : (
              <strong>—</strong>
            )}
          </div>
          <div className="finding-overview-item">
            <span>Severity</span>
            <SeverityBadge severity={finding.severity} />
          </div>
          <div className="finding-overview-item">
            <span>Status</span>
            <StatusIndicator status={finding.status} />
          </div>
          <div className="finding-overview-item">
            <span>Discovered</span>
            <strong>{formatShortDate(finding.discovered_at)}</strong>
          </div>
          <div className="finding-overview-item">
            <span>Last Updated</span>
            <strong>{formatShortDate(finding.updated_at)}</strong>
          </div>
          <div className="finding-overview-item">
            <span>CVE IDs</span>
            <strong>{finding.cve_ids || "—"}</strong>
          </div>
          <div className="finding-overview-item">
            <span>CWE IDs</span>
            <strong>{finding.cwe_ids || "—"}</strong>
          </div>
        </div>
      </section>

      {intelligence.length > 0 && (
        <section className="card finding-content-card">
          <div className="section-heading">
            <h2>CVE &amp; MITRE ATT&amp;CK Mapping</h2>
            <p>
              Matched CISA KEV status, CAPEC patterns, ATT&amp;CK techniques,
              and active MITRE mitigations.
            </p>
          </div>
          <div className="cve-map-list">
            {intelligence.map((item, index) => {
              const mitigationText = formatMitigationsText(item);
              return (
                <CveMappingCard
                  key={item.cve_id || `cwe-${index}`}
                  result={item}
                  actions={
                    mitigationText && !finding.remediation ? (
                      <button
                        type="button"
                        className="secondary-button"
                        disabled={updating}
                        onClick={() =>
                          handleUpdate({ remediation: mitigationText })
                        }
                      >
                        Apply Mitigation to Remediation
                      </button>
                    ) : undefined
                  }
                />
              );
            })}
          </div>
        </section>
      )}

      <section className="card finding-content-card">
        <div className="section-heading">
          <h2>Description</h2>
          <p>Summary of the identified security issue.</p>
        </div>
        <div className="finding-content">
          <p>{finding.description || "No description provided."}</p>
        </div>
      </section>

      <section className="card finding-content-card">
        <div className="section-heading">
          <h2>Evidence</h2>
          <p>Assessment evidence associated with this finding.</p>
        </div>
        <div className="finding-evidence">
          <div className="finding-evidence-marker" aria-hidden="true">
            !
          </div>
          <p>{finding.evidence || "No evidence recorded."}</p>
        </div>
      </section>

      <div className="finding-two-column">
        <section className="card finding-content-card">
          <div className="section-heading">
            <h2>Impact</h2>
            <p>Potential security consequences.</p>
          </div>
          <div className="finding-content">
            <p>{finding.impact || "No impact summary provided."}</p>
          </div>
        </section>

        <section className="card finding-content-card">
          <div className="section-heading">
            <h2>Remediation</h2>
            <p>Recommended corrective action.</p>
          </div>
          <div className="finding-content">
            <p>{finding.remediation || "No remediation steps provided."}</p>
          </div>
        </section>
      </div>

      <section className="card finding-content-card">
        <div
          className="section-heading"
          style={{
            display: "flex",
            justifyContent: "space-between",
            alignItems: "center",
            gap: "12px",
            flexWrap: "wrap",
          }}
        >
          <div>
            <h2>Verification Checks</h2>
            <p>
              Non-destructive, scope-checked verification steps requiring your
              explicit approval before execution.
            </p>
          </div>
          <button
            type="button"
            className="secondary-button"
            onClick={handleSuggestChecks}
            disabled={proposing || Boolean(runningProposalId)}
          >
            {proposing ? "Checking..." : "Suggest Verification Checks"}
          </button>
        </div>

        {proposals.length > 0 && (
          <div className="cve-tech-list">
            {proposals.map((prop) => (
              <div key={prop.proposal_id} className="cve-tech-item">
                <div
                  className="cve-tech-head"
                  style={{ justifyContent: "space-between" }}
                >
                  <div>
                    <strong>{prop.title}</strong>{" "}
                    <span className="cve-chip">
                      {prop.installed ? "Installed" : "Not Installed"}
                    </span>
                    {prop.non_destructive && (
                      <span className="cve-chip cve-chip-tactic">
                        Non-destructive
                      </span>
                    )}
                  </div>
                  <button
                    type="button"
                    className="primary-button"
                    disabled={
                      !prop.installed || Boolean(runningProposalId) || proposing
                    }
                    onClick={() => handleRunProposal(prop)}
                  >
                    {runningProposalId === prop.proposal_id
                      ? "Running..."
                      : "Approve & Run"}
                  </button>
                </div>
                <p
                  style={{
                    margin: "6px 0 4px",
                    fontSize: "12px",
                    color: "#b8b1a5",
                  }}
                >
                  {prop.rationale}
                </p>
                <code style={{ fontSize: "11px", color: "#e0c27a" }}>
                  {prop.tool_id} {prop.args.join(" ")}
                </code>
              </div>
            ))}
          </div>
        )}

        {verificationOutcome && (
          <div className="cve-map-note" style={{ marginTop: "12px" }}>
            <strong>{verificationOutcome.summary}</strong> (evidence appended to
            this finding)
          </div>
        )}
      </section>

      <div className="finding-details-footer">
        <button
          className="secondary-button"
          type="button"
          onClick={() => navigate("/findings")}
        >
          &larr; Back to Findings
        </button>
      </div>
    </div>
  );
}
