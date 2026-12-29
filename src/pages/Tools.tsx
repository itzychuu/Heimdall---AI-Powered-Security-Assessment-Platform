import { useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useNavigate } from "react-router-dom";

import {
  Activity,
  ArrowRight,
  Box,
  Globe,
  KeyRound,
  Network,
  Search,
  ShieldAlert,
  Terminal,
  Wifi,
} from "lucide-react";

import { tools as builtInTools } from "../data/tools";
import type { CustomToolRecord } from "../data/workspace";
import type {
  SecurityTool,
  ToolCategory,
  ToolStatus,
} from "../types/tool";

import "../styles/tools.css";

interface ToolDetectionResult {
  tool_id: string;
  installed: boolean;
  executable: string | null;
  version: string | null;
}

const categories: Array<
  "All categories" | ToolCategory
> = [
  "All categories",
  "Network",
  "Web",
  "Enumeration",
  "Password",
  "Vulnerability",
  "Wireless",
  "Forensics",
  "Utility",
];

const statuses: Array<
  "All statuses" | ToolStatus
> = [
  "All statuses",
  "Installed",
  "Not Installed",
  "Unknown",
];

function ToolIcon({
  category,
}: {
  category: ToolCategory;
}) {
  if (category === "Network") {
    return <Network size={18} />;
  }

  if (category === "Web") {
    return <Globe size={18} />;
  }

  if (category === "Enumeration") {
    return <Search size={18} />;
  }

  if (category === "Password") {
    return <KeyRound size={18} />;
  }

  if (category === "Vulnerability") {
    return <ShieldAlert size={18} />;
  }

  if (category === "Wireless") {
    return <Wifi size={18} />;
  }

  if (category === "Forensics") {
    return <Activity size={18} />;
  }

  return <Box size={18} />;
}

function ToolStatus({
  status,
}: {
  status: ToolStatus;
}) {
  const statusClass = status
    .toLowerCase()
    .replace(/\s+/g, "-");

  return (
    <span
      className={`tool-status tool-status-${statusClass}`}
    >
      <span className="tool-status-dot" />
      {status}
    </span>
  );
}

export default function Tools() {
  const navigate = useNavigate();

  const [detectionResults, setDetectionResults] =
    useState<Record<string, ToolDetectionResult>>({});

  const [customTools, setCustomTools] = useState<CustomToolRecord[]>([]);
  const [isAddOpen, setIsAddOpen] = useState(false);
  const [toolName, setToolName] = useState("");
  const [toolIdInput, setToolIdInput] = useState("");
  const [toolCategory, setToolCategory] = useState<ToolCategory>("Utility");
  const [toolCommand, setToolCommand] = useState("");
  const [toolStrategy, setToolStrategy] = useState<"append" | "flag">("append");
  const [toolFlag, setToolFlag] = useState("");
  const [toolDesc, setToolDesc] = useState("");
  const [savingTool, setSavingTool] = useState(false);
  const [toolError, setToolError] = useState("");

  const [isDetecting, setIsDetecting] = useState(true);

  const [search, setSearch] = useState("");

  const [category, setCategory] =
    useState<"All categories" | ToolCategory>(
      "All categories",
    );

  const [status, setStatus] =
    useState<"All statuses" | ToolStatus>(
      "All statuses",
    );

  useEffect(() => {
    let cancelled = false;

    async function loadTools() {
      try {
        setIsDetecting(true);

        const [results, customs] = await Promise.all([
          invoke<ToolDetectionResult[]>("detect_tools"),
          invoke<CustomToolRecord[]>("list_custom_tools").catch(
            () => [] as CustomToolRecord[],
          ),
        ]);

        if (cancelled) {
          return;
        }

        const resultMap = Object.fromEntries(
          results.map((result) => [result.tool_id, result]),
        );

        setDetectionResults(resultMap);
        setCustomTools(customs);
      } catch (error) {
        console.error(
          "Failed to detect security tools:",
          error,
        );
      } finally {
        if (!cancelled) {
          setIsDetecting(false);
        }
      }
    }

    loadTools();

    return () => {
      cancelled = true;
    };
  }, []);

  async function handleSaveCustomTool(event: React.FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!toolName.trim() || !toolCommand.trim()) {
      setToolError("Tool name and command/path are required.");
      return;
    }
    if (toolStrategy === "flag" && !toolFlag.trim()) {
      setToolError("Target flag is required when strategy is Flag.");
      return;
    }

    setSavingTool(true);
    setToolError("");
    try {
      const saved = await invoke<CustomToolRecord>("save_custom_tool", {
        tool: {
          id: toolIdInput.trim(),
          name: toolName.trim(),
          description: toolDesc.trim(),
          category: toolCategory,
          command: toolCommand.trim(),
          target_strategy: toolStrategy,
          target_flag: toolStrategy === "flag" ? toolFlag.trim() : "",
        },
      });
      setCustomTools((current) => [saved, ...current.filter((t) => t.id !== saved.id)]);
      const updatedDetections = await invoke<ToolDetectionResult[]>("detect_tools");
      setDetectionResults(
        Object.fromEntries(updatedDetections.map((r) => [r.tool_id, r])),
      );
      setToolName("");
      setToolIdInput("");
      setToolCommand("");
      setToolFlag("");
      setToolDesc("");
      setToolStrategy("append");
      setIsAddOpen(false);
    } catch (err) {
      setToolError(String(err));
    } finally {
      setSavingTool(false);
    }
  }

  const allTools: Array<SecurityTool & { isCustom?: boolean }> = useMemo(() => {
    const mappedCustom: Array<SecurityTool & { isCustom?: boolean }> = customTools.map(
      (ct) => ({
        id: ct.id,
        name: ct.name,
        description: ct.description || "Custom security tool or script.",
        category: (ct.category as ToolCategory) || "Utility",
        command: ct.command,
        status: "Unknown",
        isCustom: true,
      }),
    );
    return [...builtInTools, ...mappedCustom];
  }, [customTools]);

  const filteredTools = useMemo(() => {
    const query = search.trim().toLowerCase();

    return allTools.filter((tool) => {
      const detection = detectionResults[tool.id];

      const actualStatus: ToolStatus =
        detection?.installed
          ? "Installed"
          : isDetecting
            ? "Unknown"
            : "Not Installed";

      const matchesSearch =
        !query ||
        tool.name.toLowerCase().includes(query) ||
        tool.description
          .toLowerCase()
          .includes(query) ||
        tool.command
          .toLowerCase()
          .includes(query);

      const matchesCategory =
        category === "All categories" ||
        tool.category === category;

      const matchesStatus =
        status === "All statuses" ||
        actualStatus === status;

      return (
        matchesSearch &&
        matchesCategory &&
        matchesStatus
      );
    });
  }, [
    allTools,
    search,
    category,
    status,
    detectionResults,
    isDetecting,
  ]);

  const installedCount = Object.values(
    detectionResults,
  ).filter((result) => result.installed).length;

  return (
    <div className="page tools-page">
      <div className="tools-header" style={{ display: "flex", justifyContent: "space-between", alignItems: "flex-end", gap: "16px" }}>
        <div>
          <h1>Tools</h1>

          <p>
            Manage and access the security tools available
            to Heimdall.
          </p>
        </div>

        <button
          type="button"
          className="primary-button"
          onClick={() => setIsAddOpen(true)}
        >
          <span>+</span>
          Add Custom Tool
        </button>
      </div>

      <section className="card tools-card">
        {/* Toolbar */}
        <div className="tools-toolbar">
          <div className="tools-search">
            <Search
              className="tools-search-icon"
              size={17}
            />

            <input
              type="text"
              value={search}
              onChange={(event) =>
                setSearch(event.target.value)
              }
              placeholder="Search tools..."
              aria-label="Search tools"
            />
          </div>

          <div className="tools-filters">
            <select
              value={category}
              onChange={(event) =>
                setCategory(
                  event.target.value as
                    | "All categories"
                    | ToolCategory,
                )
              }
              aria-label="Filter by category"
            >
              {categories.map((item) => (
                <option
                  key={item}
                  value={item}
                >
                  {item}
                </option>
              ))}
            </select>

            <select
              value={status}
              onChange={(event) =>
                setStatus(
                  event.target.value as
                    | "All statuses"
                    | ToolStatus,
                )
              }
              aria-label="Filter by status"
            >
              {statuses.map((item) => (
                <option
                  key={item}
                  value={item}
                >
                  {item}
                </option>
              ))}
            </select>
          </div>
        </div>

        {/* Summary */}
        <div className="tools-summary">
          <span>
            {filteredTools.length}{" "}
            {filteredTools.length === 1
              ? "tool"
              : "tools"}
          </span>

          <span>
            {installedCount} installed
          </span>
        </div>

        {/* Tool Grid */}
        <div className="tools-grid">
          {filteredTools.map((tool) => {
            const detection =
              detectionResults[tool.id];

            const actualStatus: ToolStatus =
              detection?.installed
                ? "Installed"
                : isDetecting
                  ? "Unknown"
                  : "Not Installed";

            return (
              <article
                key={tool.id}
                className="tool-card"
              >
                {/* Card Header */}
                <div className="tool-card-header">
                  <div className="tool-icon">
                    <ToolIcon
                      category={tool.category}
                    />
                  </div>

                  <ToolStatus
                    status={actualStatus}
                  />
                </div>

                {/* Card Body */}
                <div className="tool-card-body">
                  <div className="tool-title-row">
                    <h2>{tool.name}</h2>

                    <span className="tool-category">
                      {tool.isCustom ? `Custom · ${tool.category}` : tool.category}
                    </span>
                  </div>

                  <p>{tool.description}</p>
                </div>

                {/* Card Footer */}
                <div className="tool-card-footer">
                  <div className="tool-command">
                    <Terminal size={13} />

                    <code>{tool.command}</code>

                    {detection?.version ? (
                      <span>
                        {detection.version}
                      </span>
                    ) : tool.version ? (
                      <span>
                        {tool.version}
                      </span>
                    ) : null}
                  </div>

                  <button
                    className="tool-open-button"
                    aria-label={`Open ${tool.name}`}
                    onClick={() =>
                      navigate(
                        `/tools/${tool.id}`,
                      )
                    }
                  >
                    <ArrowRight size={16} />
                  </button>
                </div>
              </article>
            );
          })}
        </div>

        {/* Empty State */}
        {filteredTools.length === 0 && (
          <div className="tools-empty-state">
            <div className="tools-empty-icon">
              <Search size={22} />
            </div>

            <h2>No tools found</h2>

            <p>
              Try changing your search or filters.
            </p>
          </div>
        )}
      </section>

      {isAddOpen && (
        <div
          className="modal-overlay"
          role="presentation"
          onMouseDown={(event) => {
            if (event.target === event.currentTarget && !savingTool) {
              setIsAddOpen(false);
            }
          }}
        >
          <div
            className="modal"
            role="dialog"
            aria-modal="true"
            aria-labelledby="add-custom-tool-title"
          >
            <div className="modal-header">
              <div>
                <h2 id="add-custom-tool-title">Add Custom Tool</h2>
                <p>Register a local CLI binary or script in Heimdall.</p>
              </div>
              <button
                type="button"
                className="modal-close"
                onClick={() => setIsAddOpen(false)}
                disabled={savingTool}
                aria-label="Close"
              >
                ×
              </button>
            </div>

            <form onSubmit={handleSaveCustomTool}>
              <div className="modal-body">
                <div className="form-row">
                  <div className="form-field">
                    <label htmlFor="ct-name">
                      Name <span className="required">*</span>
                    </label>
                    <input
                      id="ct-name"
                      type="text"
                      value={toolName}
                      onChange={(e) => setToolName(e.target.value)}
                      placeholder="e.g. Custom Subdomain Scanner"
                      autoFocus
                      disabled={savingTool}
                    />
                  </div>
                  <div className="form-field">
                    <label htmlFor="ct-id">ID (optional slug)</label>
                    <input
                      id="ct-id"
                      type="text"
                      value={toolIdInput}
                      onChange={(e) => setToolIdInput(e.target.value)}
                      placeholder="auto-generated"
                      disabled={savingTool}
                    />
                  </div>
                </div>

                <div className="form-field">
                  <label htmlFor="ct-command">
                    Command or Executable Path <span className="required">*</span>
                  </label>
                  <input
                    id="ct-command"
                    type="text"
                    value={toolCommand}
                    onChange={(e) => setToolCommand(e.target.value)}
                    placeholder="e.g. httpx or C:\tools\scanner.exe"
                    disabled={savingTool}
                  />
                </div>

                <div className="form-row">
                  <div className="form-field">
                    <label htmlFor="ct-category">Category</label>
                    <select
                      id="ct-category"
                      value={toolCategory}
                      onChange={(e) =>
                        setToolCategory(e.target.value as ToolCategory)
                      }
                      disabled={savingTool}
                    >
                      {categories
                        .filter((c) => c !== "All categories")
                        .map((c) => (
                          <option key={c} value={c}>
                            {c}
                          </option>
                        ))}
                    </select>
                  </div>
                  <div className="form-field">
                    <label htmlFor="ct-strategy">Target Strategy</label>
                    <select
                      id="ct-strategy"
                      value={toolStrategy}
                      onChange={(e) =>
                        setToolStrategy(e.target.value as "append" | "flag")
                      }
                      disabled={savingTool}
                    >
                      <option value="append">Append target</option>
                      <option value="flag">Flag + target</option>
                    </select>
                  </div>
                </div>

                {toolStrategy === "flag" && (
                  <div className="form-field">
                    <label htmlFor="ct-flag">
                      Target Flag <span className="required">*</span>
                    </label>
                    <input
                      id="ct-flag"
                      type="text"
                      value={toolFlag}
                      onChange={(e) => setToolFlag(e.target.value)}
                      placeholder="e.g. -u or -h"
                      disabled={savingTool}
                    />
                  </div>
                )}

                <div className="form-field">
                  <label htmlFor="ct-desc">Description</label>
                  <textarea
                    id="ct-desc"
                    value={toolDesc}
                    onChange={(e) => setToolDesc(e.target.value)}
                    placeholder="What this tool or script checks"
                    disabled={savingTool}
                  />
                </div>

                {toolError && <span className="form-error">{toolError}</span>}
              </div>

              <div className="modal-footer">
                <button
                  type="button"
                  className="secondary-button"
                  onClick={() => setIsAddOpen(false)}
                  disabled={savingTool}
                >
                  Cancel
                </button>
                <button
                  type="submit"
                  className="primary-button"
                  disabled={savingTool || !toolName.trim() || !toolCommand.trim()}
                >
                  {savingTool ? "Saving..." : "Save Tool"}
                </button>
              </div>
            </form>
          </div>
        </div>
      )}
    </div>
  );
}