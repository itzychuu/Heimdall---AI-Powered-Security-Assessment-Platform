import { useNavigate } from "react-router-dom";
import { ArrowRight, Globe, Network, ScanLine } from "lucide-react";

import Card from "./Card";
import type { BackendScanResult } from "../../data/workspace";

function AssessmentIcon({ targetType }: { targetType: string }) {
  if (targetType === "Network") {
    return <Network size={18} />;
  }
  return <Globe size={18} />;
}

export default function ActiveAssessments({
  scans = [],
}: {
  scans?: BackendScanResult[];
}) {
  const navigate = useNavigate();

  return (
    <Card className="active-assessments">
      <div className="section-header">
        <div>
          <h2>Active Assessments</h2>
          <p>Security assessments currently running.</p>
        </div>

        <span className="assessment-count">{scans.length} active</span>
      </div>

      <div className="assessment-list">
        {scans.length === 0 ? (
          <p>No active assessments.</p>
        ) : (
          scans.map((scan) => (
            <button
              key={scan.scan_id}
              type="button"
              className="assessment-item"
              onClick={() => navigate(`/scans/${scan.scan_id}`)}
            >
              <div className="assessment-icon">
                <AssessmentIcon targetType={scan.target_type} />
              </div>

              <div className="assessment-info">
                <div className="assessment-title-row">
                  <span className="assessment-title">{scan.name}</span>
                  <span className="assessment-status">
                    <span className="status-dot" />
                    Running
                  </span>
                </div>
                <span className="assessment-target">{scan.target}</span>
              </div>

              <div className="assessment-meta">
                <span>{scan.tool_id}</span>
                <span>{scan.project}</span>
              </div>

              <ArrowRight className="assessment-arrow" size={16} />
            </button>
          ))
        )}
      </div>

      <button
        type="button"
        className="assessment-view-all"
        onClick={() => navigate("/projects")}
      >
        View projects
        <ScanLine size={14} />
        <ArrowRight size={14} />
      </button>
    </Card>
  );
}
