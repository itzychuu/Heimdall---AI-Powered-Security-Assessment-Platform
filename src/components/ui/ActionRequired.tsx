import { useNavigate } from "react-router-dom";
import {
  AlertTriangle,
  ArrowRight,
  CircleAlert,
  ScanLine,
} from "lucide-react";

import Card from "./Card";
import type { DashboardActionItem } from "../../data/workspace";

function ActionIcon({ kind }: { kind: DashboardActionItem["kind"] }) {
  if (kind === "critical") {
    return <CircleAlert size={18} />;
  }
  if (kind === "high") {
    return <AlertTriangle size={18} />;
  }
  return <ScanLine size={18} />;
}

export default function ActionRequired({
  items = [],
}: {
  items?: DashboardActionItem[];
}) {
  const navigate = useNavigate();

  return (
    <Card className="action-required">
      <div className="section-header">
        <div>
          <h2>Action Required</h2>
          <p>Items that may require your attention.</p>
        </div>
      </div>

      <div className="action-list">
        {items.length === 0 ? (
          <p>No items require attention.</p>
        ) : (
          items.map((item) => (
            <button
              key={`${item.kind}-${item.id}`}
              type="button"
              className={`action-item action-${item.kind}`}
              onClick={() => navigate(item.route)}
            >
              <div className="action-icon">
                <ActionIcon kind={item.kind} />
              </div>

              <div className="action-content">
                <span className="action-title">{item.title}</span>
                <span className="action-description">{item.description}</span>
              </div>

              <div className="action-arrow">
                <ArrowRight size={16} />
              </div>
            </button>
          ))
        )}
      </div>

      <button
        type="button"
        className="action-view-all"
        onClick={() => navigate("/findings")}
      >
        View all findings
        <ArrowRight size={14} />
      </button>
    </Card>
  );
}
