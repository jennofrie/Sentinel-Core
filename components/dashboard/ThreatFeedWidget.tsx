"use client";

import { useEffect, useState } from "react";
import { AlertTriangle, Shield, TrendingUp, Clock } from "lucide-react";

interface ThreatFeedItem {
  id: string;
  severity: "critical" | "high" | "medium" | "low";
  type: string;
  description: string;
  timestamp: Date;
  source: string;
}

export default function ThreatFeedWidget() {
  const [threats, setThreats] = useState<ThreatFeedItem[]>([]);
  const [loading, setLoading] = useState(true);

  useEffect(() => {
    // Simulate real-time threat feed
    // In production, this would connect to actual threat intelligence APIs
    const mockThreats: ThreatFeedItem[] = [
      {
        id: "1",
        severity: "critical",
        type: "Zero-Day Exploit",
        description: "CVE-2026-1234: Remote Code Execution in common web framework",
        timestamp: new Date(Date.now() - 1000 * 60 * 15), // 15 min ago
        source: "CISA",
      },
      {
        id: "2",
        severity: "high",
        type: "Phishing Campaign",
        description: "Widespread credential harvesting targeting cloud platforms",
        timestamp: new Date(Date.now() - 1000 * 60 * 45), // 45 min ago
        source: "FBI Cyber",
      },
      {
        id: "3",
        severity: "medium",
        type: "Vulnerability",
        description: "Patch available for SSL/TLS implementation flaw",
        timestamp: new Date(Date.now() - 1000 * 60 * 120), // 2 hours ago
        source: "NIST NVD",
      },
      {
        id: "4",
        severity: "high",
        type: "Malware Distribution",
        description: "Ransomware variant targeting healthcare sector",
        timestamp: new Date(Date.now() - 1000 * 60 * 180), // 3 hours ago
        source: "MS-ISAC",
      },
    ];

    setTimeout(() => {
      setThreats(mockThreats);
      setLoading(false);
    }, 1000);

    // Simulate real-time updates
    const interval = setInterval(() => {
      // In production, fetch new threats from API
      // For now, just shuffle existing threats to simulate updates
      setThreats((prev) => [...prev.sort(() => Math.random() - 0.5)]);
    }, 30000); // Update every 30 seconds

    return () => clearInterval(interval);
  }, []);

  const getSeverityColor = (severity: string) => {
    switch (severity) {
      case "critical":
        return "border-signal-red/50 bg-signal-red/10";
      case "high":
        return "border-yellow-500/50 bg-yellow-500/10";
      case "medium":
        return "border-blue-500/50 bg-blue-500/10";
      default:
        return "border-safe-cyan/50 bg-safe-cyan/10";
    }
  };

  const getSeverityIcon = (severity: string) => {
    switch (severity) {
      case "critical":
      case "high":
        return <AlertTriangle className="w-5 h-5" />;
      case "medium":
        return <TrendingUp className="w-5 h-5" />;
      default:
        return <Shield className="w-5 h-5" />;
    }
  };

  const getTimeAgo = (timestamp: Date) => {
    const now = new Date();
    const diff = now.getTime() - timestamp.getTime();
    const minutes = Math.floor(diff / 60000);
    const hours = Math.floor(minutes / 60);

    if (hours > 0) return `${hours}h ago`;
    if (minutes > 0) return `${minutes}m ago`;
    return "Just now";
  };

  return (
    <div className="glass-panel rounded-lg p-6 h-full">
      <div className="flex items-center justify-between mb-4">
        <h3 className="text-lg font-bold tracking-wide">THREAT INTELLIGENCE FEED</h3>
        <div className="flex items-center gap-2 text-sm text-slate-400">
          <div className="w-2 h-2 rounded-full bg-safe-cyan animate-pulse" />
          <span className="font-mono">LIVE</span>
        </div>
      </div>

      {loading ? (
        <div className="space-y-3">
          {[1, 2, 3, 4].map((i) => (
            <div
              key={i}
              className="h-20 bg-white/5 rounded-lg animate-pulse"
            />
          ))}
        </div>
      ) : (
        <div className="space-y-3 max-h-[400px] overflow-y-auto custom-scrollbar">
          {threats.map((threat) => (
            <div
              key={threat.id}
              className={`border rounded-lg p-4 transition-all hover:scale-[1.02] cursor-pointer ${getSeverityColor(
                threat.severity
              )}`}
            >
              <div className="flex items-start gap-3">
                <div
                  className={`mt-0.5 ${
                    threat.severity === "critical" || threat.severity === "high"
                      ? "text-signal-red"
                      : threat.severity === "medium"
                      ? "text-blue-400"
                      : "text-safe-cyan"
                  }`}
                >
                  {getSeverityIcon(threat.severity)}
                </div>
                <div className="flex-1 min-w-0">
                  <div className="flex items-center gap-2 mb-1">
                    <span
                      className={`text-xs font-bold uppercase px-2 py-0.5 rounded ${
                        threat.severity === "critical"
                          ? "bg-signal-red text-white"
                          : threat.severity === "high"
                          ? "bg-yellow-500 text-black"
                          : threat.severity === "medium"
                          ? "bg-blue-500 text-white"
                          : "bg-safe-cyan text-black"
                      }`}
                    >
                      {threat.severity}
                    </span>
                    <span className="text-xs text-slate-400 font-mono">
                      {threat.type}
                    </span>
                  </div>
                  <p className="text-sm text-white mb-2 leading-tight">
                    {threat.description}
                  </p>
                  <div className="flex items-center gap-4 text-xs text-slate-400">
                    <div className="flex items-center gap-1">
                      <Clock className="w-3 h-3" />
                      <span className="font-mono">{getTimeAgo(threat.timestamp)}</span>
                    </div>
                    <span className="font-mono">Source: {threat.source}</span>
                  </div>
                </div>
              </div>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
