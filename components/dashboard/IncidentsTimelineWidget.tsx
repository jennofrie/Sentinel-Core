"use client";

import { useEffect, useState } from "react";
import { Clock, Shield, AlertTriangle, CheckCircle2, XCircle } from "lucide-react";

interface Incident {
  id: string;
  timestamp: Date;
  title: string;
  severity: "critical" | "high" | "medium" | "low" | "info";
  status: "active" | "investigating" | "resolved" | "false-positive";
  category: string;
  affectedSystems: number;
}

export default function IncidentsTimelineWidget() {
  const [incidents, setIncidents] = useState<Incident[]>([]);
  const [filter, setFilter] = useState<"all" | "active" | "resolved">("all");

  useEffect(() => {
    // Simulate incident timeline
    // In production, this would fetch from Supabase history + correlation engine
    const mockIncidents: Incident[] = [
      {
        id: "INC-2026-001",
        timestamp: new Date(Date.now() - 1000 * 60 * 30), // 30 min ago
        title: "Suspicious IP detected accessing critical infrastructure",
        severity: "high",
        status: "investigating",
        category: "Intrusion Attempt",
        affectedSystems: 3,
      },
      {
        id: "INC-2026-002",
        timestamp: new Date(Date.now() - 1000 * 60 * 90), // 1.5 hours ago
        title: "Multiple failed authentication attempts from unknown source",
        severity: "medium",
        status: "active",
        category: "Brute Force",
        affectedSystems: 1,
      },
      {
        id: "INC-2026-003",
        timestamp: new Date(Date.now() - 1000 * 60 * 180), // 3 hours ago
        title: "Malicious domain correlation: 5 indicators linked",
        severity: "critical",
        status: "resolved",
        category: "Phishing Campaign",
        affectedSystems: 12,
      },
      {
        id: "INC-2026-004",
        timestamp: new Date(Date.now() - 1000 * 60 * 240), // 4 hours ago
        title: "Anomalous network traffic detected",
        severity: "low",
        status: "false-positive",
        category: "Network Anomaly",
        affectedSystems: 0,
      },
      {
        id: "INC-2026-005",
        timestamp: new Date(Date.now() - 1000 * 60 * 360), // 6 hours ago
        title: "CVE-2026-1234 exposure detected in web services",
        severity: "high",
        status: "resolved",
        category: "Vulnerability",
        affectedSystems: 8,
      },
    ];

    setIncidents(mockIncidents);
  }, []);

  const filteredIncidents = incidents.filter((incident) => {
    if (filter === "all") return true;
    if (filter === "active") return incident.status === "active" || incident.status === "investigating";
    if (filter === "resolved") return incident.status === "resolved" || incident.status === "false-positive";
    return true;
  });

  const getSeverityColor = (severity: string) => {
    switch (severity) {
      case "critical":
        return "bg-signal-red/20 border-signal-red/50 text-signal-red";
      case "high":
        return "bg-yellow-500/20 border-yellow-500/50 text-yellow-400";
      case "medium":
        return "bg-blue-500/20 border-blue-500/50 text-blue-400";
      case "low":
        return "bg-safe-cyan/20 border-safe-cyan/50 text-safe-cyan";
      default:
        return "bg-slate-500/20 border-slate-500/50 text-slate-400";
    }
  };

  const getStatusIcon = (status: string) => {
    switch (status) {
      case "active":
        return <AlertTriangle className="w-4 h-4 text-signal-red animate-pulse" />;
      case "investigating":
        return <Shield className="w-4 h-4 text-yellow-400" />;
      case "resolved":
        return <CheckCircle2 className="w-4 h-4 text-emerald-400" />;
      case "false-positive":
        return <XCircle className="w-4 h-4 text-slate-400" />;
      default:
        return null;
    }
  };

  const getTimeAgo = (timestamp: Date) => {
    const now = new Date();
    const diff = now.getTime() - timestamp.getTime();
    const minutes = Math.floor(diff / 60000);
    const hours = Math.floor(minutes / 60);

    if (hours > 0) return `${hours}h ${minutes % 60}m ago`;
    return `${minutes}m ago`;
  };

  const activeCount = incidents.filter(
    (i) => i.status === "active" || i.status === "investigating"
  ).length;
  const resolvedCount = incidents.filter(
    (i) => i.status === "resolved" || i.status === "false-positive"
  ).length;

  return (
    <div className="glass-panel rounded-lg p-6 h-full">
      <div className="flex items-center justify-between mb-4">
        <h3 className="text-lg font-bold tracking-wide">INCIDENTS TIMELINE</h3>
        <div className="flex items-center gap-2 text-xs">
          <div className="flex items-center gap-1 px-2 py-1 rounded bg-signal-red/20 border border-signal-red/50">
            <AlertTriangle className="w-3 h-3 text-signal-red" />
            <span className="font-mono text-signal-red">{activeCount} Active</span>
          </div>
          <div className="flex items-center gap-1 px-2 py-1 rounded bg-emerald-400/20 border border-emerald-400/50">
            <CheckCircle2 className="w-3 h-3 text-emerald-400" />
            <span className="font-mono text-emerald-400">{resolvedCount} Resolved</span>
          </div>
        </div>
      </div>

      {/* Filter Tabs */}
      <div className="flex gap-2 mb-4">
        <button
          onClick={() => setFilter("all")}
          className={`px-3 py-1 text-sm rounded transition-all ${
            filter === "all"
              ? "bg-safe-cyan/30 border border-safe-cyan/50 text-safe-cyan"
              : "bg-white/5 border border-white/10 text-slate-400 hover:bg-white/10"
          }`}
        >
          All ({incidents.length})
        </button>
        <button
          onClick={() => setFilter("active")}
          className={`px-3 py-1 text-sm rounded transition-all ${
            filter === "active"
              ? "bg-signal-red/30 border border-signal-red/50 text-signal-red"
              : "bg-white/5 border border-white/10 text-slate-400 hover:bg-white/10"
          }`}
        >
          Active ({activeCount})
        </button>
        <button
          onClick={() => setFilter("resolved")}
          className={`px-3 py-1 text-sm rounded transition-all ${
            filter === "resolved"
              ? "bg-emerald-400/30 border border-emerald-400/50 text-emerald-400"
              : "bg-white/5 border border-white/10 text-slate-400 hover:bg-white/10"
          }`}
        >
          Resolved ({resolvedCount})
        </button>
      </div>

      {/* Timeline */}
      <div className="space-y-3 max-h-[400px] overflow-y-auto custom-scrollbar">
        {filteredIncidents.map((incident, index) => (
          <div key={incident.id} className="relative">
            {/* Timeline Connector */}
            {index < filteredIncidents.length - 1 && (
              <div className="absolute left-[21px] top-8 w-0.5 h-full bg-gradient-to-b from-safe-cyan/50 to-transparent" />
            )}

            <div className="flex gap-3">
              {/* Timeline Dot */}
              <div className="relative z-10 flex-shrink-0">
                <div
                  className={`w-10 h-10 rounded-full border-2 flex items-center justify-center ${
                    incident.status === "active" || incident.status === "investigating"
                      ? "bg-signal-red/20 border-signal-red animate-pulse"
                      : "bg-white/5 border-white/20"
                  }`}
                >
                  {getStatusIcon(incident.status)}
                </div>
              </div>

              {/* Incident Card */}
              <div className="flex-1 min-w-0 border border-white/10 rounded-lg p-3 bg-white/5 hover:bg-white/10 transition-all cursor-pointer">
                <div className="flex items-start justify-between gap-2 mb-2">
                  <div className="flex-1 min-w-0">
                    <div className="flex items-center gap-2 mb-1">
                      <span
                        className={`text-xs font-bold uppercase px-2 py-0.5 rounded border ${getSeverityColor(
                          incident.severity
                        )}`}
                      >
                        {incident.severity}
                      </span>
                      <span className="text-xs text-slate-400 font-mono">{incident.id}</span>
                    </div>
                    <p className="text-sm font-semibold text-white mb-1 leading-tight">
                      {incident.title}
                    </p>
                  </div>
                </div>

                <div className="flex items-center gap-4 text-xs text-slate-400">
                  <div className="flex items-center gap-1">
                    <Clock className="w-3 h-3" />
                    <span className="font-mono">{getTimeAgo(incident.timestamp)}</span>
                  </div>
                  <span className="font-mono">{incident.category}</span>
                  {incident.affectedSystems > 0 && (
                    <span className="font-mono text-yellow-400">
                      {incident.affectedSystems} systems
                    </span>
                  )}
                  <span
                    className={`ml-auto uppercase font-bold ${
                      incident.status === "active"
                        ? "text-signal-red"
                        : incident.status === "investigating"
                        ? "text-yellow-400"
                        : incident.status === "resolved"
                        ? "text-emerald-400"
                        : "text-slate-400"
                    }`}
                  >
                    {incident.status.replace("-", " ")}
                  </span>
                </div>
              </div>
            </div>
          </div>
        ))}
      </div>
    </div>
  );
}
