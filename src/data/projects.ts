export type ProjectStatus = "Active" | "Paused" | "Completed";

export interface Project {
  id: number;
  name: string;
  description: string;
  targets: number;
  scans: number;
  findings: number;
  critical: number;
  status: ProjectStatus;
  lastActivity: string;
}

export const projects: Project[] = [];