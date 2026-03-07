import { NextRequest, NextResponse } from "next/server";
import { getThreatIntel } from "@/lib/intel-service";
import type { IOCType } from "@/types/intel";

/**
 * API Route: /api/scan
 * Secure proxy for threat intelligence queries
 * Client NEVER calls external APIs directly - all requests go through here
 */

const VALIDATION_PATTERNS: Record<IOCType, RegExp> = {
  ipv4: /^(\d{1,3}\.){3}\d{1,3}$/,
  domain: /^([a-zA-Z0-9]([a-zA-Z0-9\-]{0,61}[a-zA-Z0-9])?\.)+[a-zA-Z]{2,}$/,
  md5: /^[a-fA-F0-9]{32}$/,
  sha1: /^[a-fA-F0-9]{40}$/,
  sha256: /^[a-fA-F0-9]{64}$/,
};

function detectIOCType(query: string): IOCType | null {
  for (const [type, pattern] of Object.entries(VALIDATION_PATTERNS) as [IOCType, RegExp][]) {
    if (pattern.test(query)) {
      return type;
    }
  }
  return null;
}

export async function GET(request: NextRequest) {
  try {
    const searchParams = request.nextUrl.searchParams;
    const query = searchParams.get("query");

    if (!query || query.trim().length === 0) {
      return NextResponse.json(
        { error: "Query parameter is required" },
        { status: 400 }
      );
    }

    const trimmed = query.trim();
    const iocType = detectIOCType(trimmed);

    if (!iocType) {
      return NextResponse.json(
        { error: "Invalid query format. Please provide a valid IP address, domain, or file hash (MD5/SHA1/SHA256)." },
        { status: 400 }
      );
    }

    const result = await getThreatIntel(trimmed, iocType);

    return NextResponse.json(result);
  } catch (error) {
    if (error instanceof Error) {
      if (error.message === "MISSING_PROD_KEYS") {
        return NextResponse.json(
          { error: "MISSING_PROD_KEYS: Required API keys are not configured" },
          { status: 500 }
        );
      }

      console.error("Threat intelligence fetch error:", error);
      return NextResponse.json(
        { error: error.message || "Failed to fetch threat intelligence" },
        { status: 500 }
      );
    }

    return NextResponse.json(
      { error: "Unknown error occurred while fetching threat intelligence" },
      { status: 500 }
    );
  }
}
