import LayoutShell from "@/components/LayoutShell";
import CommandCenter from "@/components/dashboard/CommandCenter";
import ThreatFeedWidget from "@/components/dashboard/ThreatFeedWidget";
import SystemHealthWidget from "@/components/dashboard/SystemHealthWidget";
import IncidentsTimelineWidget from "@/components/dashboard/IncidentsTimelineWidget";
import ProtectedRoute from "@/components/auth/ProtectedRoute";

export default function DashboardPage() {
  return (
    <ProtectedRoute>
      <LayoutShell>
        <div className="p-8">
          {/* Header */}
          <div className="mb-8">
            <h1 className="text-4xl font-bold mb-2 bg-gradient-to-r from-safe-cyan via-blue-400 to-purple-500 bg-clip-text text-transparent">
              CYBER DEFENSE COMMAND CENTER
            </h1>
            <p className="text-slate-400 font-mono text-sm">
              Real-Time Threat Intelligence & Autonomous Defense Platform
            </p>
          </div>

          {/* Widget Grid Layout */}
          <div className="grid grid-cols-1 lg:grid-cols-3 gap-6 mb-6">
            {/* Left Column: Threat Feed (Tall) */}
            <div className="lg:col-span-1">
              <ThreatFeedWidget />
            </div>

            {/* Middle Column: System Health + IOC Scanner */}
            <div className="lg:col-span-2 space-y-6">
              <SystemHealthWidget />
              <CommandCenter />
            </div>
          </div>

          {/* Bottom Row: Incidents Timeline (Full Width) */}
          <div className="grid grid-cols-1">
            <IncidentsTimelineWidget />
          </div>

          {/* Status Bar */}
          <div className="mt-6 glass-panel rounded-lg p-4">
            <div className="flex items-center justify-between text-sm">
              <div className="flex items-center gap-6">
                <div className="flex items-center gap-2">
                  <div className="w-2 h-2 rounded-full bg-safe-cyan animate-pulse" />
                  <span className="text-slate-400 font-mono">
                    System Operational
                  </span>
                </div>
                <div className="flex items-center gap-2">
                  <span className="text-slate-400">Last Update:</span>
                  <span className="text-safe-cyan font-mono">
                    {new Date().toLocaleTimeString()}
                  </span>
                </div>
              </div>
              <div className="flex items-center gap-2">
                <span className="text-slate-400">Powered by</span>
                <span className="text-safe-cyan font-bold">SentinelCore v2.0</span>
              </div>
            </div>
          </div>
        </div>
      </LayoutShell>
    </ProtectedRoute>
  );
}
