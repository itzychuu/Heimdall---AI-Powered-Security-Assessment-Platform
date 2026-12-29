import type { ReactNode } from "react";
import type { CveMappingResult } from "../../data/workspace";
import "../../styles/cve-mapping.css";

interface CveMappingCardProps {
  result: CveMappingResult;
  actions?: ReactNode;
}

export default function CveMappingCard({
  result,
  actions,
}: CveMappingCardProps) {
  return (
    <div className="cve-map-card">
      <div className="cve-map-header">
        <div className="cve-map-title-row">
          <span className="cve-map-id">
            {result.cve_id || "CWE Mapping"}
          </span>

          {result.cvss_score !== null && (
            <span className="cve-chip cve-chip-cvss">
              CVSS {result.cvss_score.toFixed(1)}
            </span>
          )}

          {result.kev && (
            <span className="cve-chip cve-chip-kev">
              CISA KEV
              {result.kev.known_ransomware === "Known" ? " · Ransomware" : ""}
            </span>
          )}
        </div>

        {actions}
      </div>

      {result.description && <p className="cve-map-desc">{result.description}</p>}

      {result.kev && (
        <div className="cve-map-note">
          Actively exploited: <strong>{result.kev.vendor_project}</strong>{" "}
          {result.kev.product} (added {result.kev.date_added}).
        </div>
      )}

      {result.cwe_ids.length > 0 && (
        <div className="cve-map-section">
          <span className="cve-map-section-title">Weaknesses (CWE)</span>
          <div className="cve-chip-row">
            {result.cwe_ids.map((cwe) => (
              <span key={cwe} className="cve-chip">
                {cwe}
              </span>
            ))}
          </div>
        </div>
      )}

      {result.capec_entries.length > 0 && (
        <div className="cve-map-section">
          <span className="cve-map-section-title">
            CAPEC Attack Patterns ({result.capec_entries.length})
          </span>
          <div className="cve-chip-row">
            {result.capec_entries.map((capec) => (
              <span key={capec.capec_id} className="cve-chip">
                {capec.capec_id}: {capec.name}
              </span>
            ))}
          </div>
        </div>
      )}

      {result.techniques.length > 0 && (
        <div className="cve-map-section">
          <span className="cve-map-section-title">
            MITRE ATT&amp;CK Techniques &amp; Mitigations (
            {result.techniques.length})
          </span>
          <div className="cve-tech-list">
            {result.techniques.map((tech) => (
              <div key={tech.technique_id} className="cve-tech-item">
                <div className="cve-tech-head">
                  <strong>
                    {tech.technique_id} — {tech.name}
                  </strong>
                  {tech.tactic &&
                    tech.tactic
                      .split(",")
                      .filter(Boolean)
                      .map((tactic) => (
                        <span
                          key={tactic}
                          className="cve-chip cve-chip-tactic"
                        >
                          {tactic}
                        </span>
                      ))}
                </div>

                {tech.mitigations.length > 0 && (
                  <ul className="cve-mit-list">
                    {tech.mitigations.map((mit) => (
                      <li key={mit.mitigation_id}>
                        <strong>
                          {mit.mitigation_id} ({mit.name}):
                        </strong>{" "}
                        {mit.description}
                      </li>
                    ))}
                  </ul>
                )}
              </div>
            ))}
          </div>
        </div>
      )}
    </div>
  );
}
