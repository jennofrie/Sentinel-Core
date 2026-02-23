"use client";

import { useEffect, useState } from "react";
import { Activity, CheckCircle2, XCircle, AlertCircle, Cpu, Database, Shield, Zap } from "lucide-react";

interface SystemModule {
  name: string;
  status: "online" | "offline" | "degraded";
  uptime: number; // percentage
  lastCheck: Date;
  responseTime: number; // ms
  icon: React.ReactNode;
}

export default function SystemHealthWidget() {
  const [modules, setModules] = useState<SystemModule[]>([]);
  const [overallHealth, setOverallHealth] = useState(100);

  useEffect(() => {
    // Simulate system health monitoring
    // In production, this would check actual API endpoints
    const mockModules: SystemModule[] = [
      {
        name: "VirusTotal API",
        status: "online",
        uptime: 99.8,
        lastCheck: new Date(),
        responseTime: 145,
        icon: <Shield className="w-5 h-5" />,
      },
      {
        name: "Shodan API",
        status: "online",
        uptime: 98.5,
        lastCheck: new Date(Date.now() - 1000 * 30),
        responseTime: 230,
        icon: <Database className="w-5 h-5" />,
      },
      {
        name: "Safe Browsing",
        status: "online",
        uptime: 99.9,
        lastCheck: new Date(Date.now() - 1000 * 15),
        responseTime: 89,
        icon: <Zap className="w-5 h-5" />,
      },
      {
        name: "AbuseIPDB",
        status: "online",
        uptime: 97.2,
        lastCheck: new Date(Date.now() - 1000 * 45),
        responseTime: 312,
        icon: <Activity className="w-5 h-5" />,
      },
      {
        name: "Threat Intel Feed",
        status: "online",
        uptime: 100.0,
        lastCheck: new Date(Date.now() - 1000 * 5),
        responseTime: 67,
        icon: <Cpu className="w-5 h-5" />,
      },
    ];

    setModules(mockModules);

    // Calculate overall health
    const avgUptime = mockModules.reduce((sum, m) => sum + m.uptime, 0) / mockModules.length;
    setOverallHealth(Math.round(avgUptime * 10) / 10);

    // Simulate periodic health checks
    const interval = setInterval(() => {
      setModules((prev) =>
        prev.map((module) => ({
          ...module,
          lastCheck: new Date(),
          responseTime: Math.floor(Math.random() * 200) + 50, // Random 50-250ms
        }))
      );
    }, 15000); // Update every 15 seconds

    return () => clearInterval(interval);
  }, []);

  const getStatusColor = (status: string) => {
    switch (status) {
      case "online":
        return "text-emerald-400";
      case "degraded":
        return "text-yellow-400";
      case "offline":
        return "text-signal-red";
      default:
        return "text-slate-400";
    }
  };

  const getStatusIcon = (status: string) => {
    switch (status) {
      case "online":
        return <CheckCircle2 className="w-4 h-4" />;
      case "degraded":
        return <AlertCircle className="w-4 h-4" />;
      case "offline":
        return <XCircle className="w-4 h-4" />;
      default:
        return null;
    }
  };

  const getHealthColor = (health: number) => {
    if (health >= 99) return "text-emerald-400";
    if (health >= 95) return "text-yellow-400";
    return "text-signal-red";
  };

  const getResponseTimeColor = (ms: number) => {
    if (ms < 100) return "text-emerald-400";
    if (ms < 300) return "text-yellow-400";
    return "text-signal-red";
  };

  return (
    <div className="glass-panel rounded-lg p-6 h-full">
      <div className="flex items-center justify-between mb-6">
        <h3 className="text-lg font-bold tracking-wide">SYSTEM HEALTH</h3>
        <div className="flex items-center gap-2">
          <span className={`text-2xl font-bold font-mono ${getHealthColor(overallHealth)}`}>
            {overallHealth}%
          </span>
          <span className="text-sm text-slate-400">Uptime</span>
        </div>
      </div>

      <div className="space-y-3">
        {modules.map((module) => (
          <div
            key={module.name}
            className="border border-white/10 rounded-lg p-4 bg-white/5 hover:bg-white/10 transition-all"
          >
            <div className="flex items-center justify-between mb-2">
              <div className="flex items-center gap-3">
                <div className="text-safe-cyan">{module.icon}</div>
                <span className="font-semibold">{module.name}</span>
              </div>
              <div className={`flex items-center gap-1 ${getStatusColor(module.status)}`}>
                {getStatusIcon(module.status)}
                <span className="text-sm uppercase font-bold">{module.status}</span>
              </div>
            </div>

            <div className="grid grid-cols-3 gap-4 text-sm">
              <div>
                <span className="text-slate-400">Uptime</span>
                <div className="font-mono text-emerald-400 font-bold">{module.uptime}%</div>
              </div>
              <div>
                <span className="text-slate-400">Response</span>
                <div className={`font-mono font-bold ${getResponseTimeColor(module.responseTime)}`}>
                  {module.responseTime}ms
                </div>
              </div>
              <div>
                <span className="text-slate-400">Last Check</span>
                <div className="font-mono text-slate-300">
                  {Math.floor((Date.now() - module.lastCheck.getTime()) / 1000)}s ago
                </div>
              </div>
            </div>

            {/* Uptime Progress Bar */}
            <div className="mt-3 h-1 bg-white/10 rounded-full overflow-hidden">
              <div
                className={`h-full transition-all ${
                  module.uptime >= 99
                    ? "bg-emerald-400"
                    : module.uptime >= 95
                    ? "bg-yellow-400"
                    : "bg-signal-red"
                }`}
                style={{ width: `${module.uptime}%` }}
              />
            </div>
          </div>
        ))}
      </div>

      {/* Overall System Status */}
      <div className="mt-6 pt-4 border-t border-white/10">
        <div className="flex items-center justify-between">
          <span className="text-sm text-slate-400">Overall System Status</span>
          <div className="flex items-center gap-2">
            {overallHealth >= 99 ? (
              <>
                <CheckCircle2 className="w-4 h-4 text-emerald-400" />
                <span className="text-sm font-bold text-emerald-400">OPERATIONAL</span>
              </>
            ) : overallHealth >= 95 ? (
              <>
                <AlertCircle className="w-4 h-4 text-yellow-400" />
                <span className="text-sm font-bold text-yellow-400">DEGRADED</span>
              </>
            ) : (
              <>
                <XCircle className="w-4 h-4 text-signal-red" />
                <span className="text-sm font-bold text-signal-red">CRITICAL</span>
              </>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}
