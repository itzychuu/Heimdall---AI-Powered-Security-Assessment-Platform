import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  FolderKanban,
  Target,
  ScanLine,
  ShieldAlert,
  AlertTriangle,
} from "lucide-react";

import MetricCard from "../components/ui/MetricCard";
import SecurityPosture from "../components/ui/SecurityPosture";
import ActionRequired from "../components/ui/ActionRequired";
import ActiveAssessments from "../components/ui/ActiveAssessments";
import type { DashboardSummary } from "../data/workspace";

export default function Dashboard() {
  const [summary, setSummary] = useState<DashboardSummary | null>(null);
  const [error, setError] = useState("");

  useEffect(() => {
    let cancelled = false;
    invoke<DashboardSummary>("get_dashboard_summary")
      .then((data) => {
        if (!cancelled) setSummary(data);
      })
      .catch((err) => {
        if (!cancelled) setError(String(err));
      });
    return () => {
      cancelled = true;
    };
  }, []);

  return (
    <div className="page">
      <h1>Dashboard</h1>
      <p>
        Welcome to Heimdall.
        {summary && (
          <span style={{ marginLeft: "10px", color: "#8f887c", fontSize: "12px" }}>
            {summary.cve_db_count.toLocaleString()} CVEs ·{" "}
            {summary.attack_techniques_count.toLocaleString()} ATT&amp;CK
            techniques
          </span>
        )}
      </p>

      {error && (
        <div className="new-scan-error" role="alert" style={{ marginTop: "14px" }}>
          {error}
        </div>
      )}

      <div className="metric-grid">
        <MetricCard
          label="Projects"
          value={summary?.projects_count ?? 0}
          description="Active projects"
          icon={<FolderKanban size={18} />}
        />

        <MetricCard
          label="Targets"
          value={summary?.targets_count ?? 0}
          description="Monitored targets"
          icon={<Target size={18} />}
        />

        <MetricCard
          label="Active Scans"
          value={summary?.active_scans_count ?? 0}
          description="Currently running"
          icon={<ScanLine size={18} />}
        />

        <MetricCard
          label="Findings"
          value={summary?.findings_count ?? 0}
          description="Discovered findings"
          icon={<ShieldAlert size={18} />}
        />

        <MetricCard
          label="Critical"
          value={summary?.critical_count ?? 0}
          description="Require attention"
          icon={<AlertTriangle size={18} />}
        />
      </div>

      <div className="dashboard-main-grid">
        <SecurityPosture data={summary?.severity_counts} />
        <ActionRequired items={summary?.action_items} />
        <ActiveAssessments scans={summary?.active_scans} />
      </div>
    </div>
  );
}
