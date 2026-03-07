/**
 * Threat Intelligence Service Layer
 * Handles data retrieval with Mock-Toggle logic and Airbag Pattern error handling
 *
 * CRITICAL: Client NEVER calls external APIs directly.
 * All API calls must go through Next.js API Routes.
 */

import type { ThreatResult, IOCType, HashData } from "@/types/intel";
import { getMockDataForQuery } from "./mock-data";
import { fetchVirusTotalIP, fetchVirusTotalDomain } from "./adapters/virustotal";
import { fetchVirusTotalHash } from "./adapters/virustotal-hash";
import { fetchShodanData } from "./adapters/shodan";
import { fetchSafeBrowsingData } from "./adapters/safebrowsing";
import { fetchAbuseIPDBData } from "./adapters/abuseipdb";

/**
 * Retrieves threat intelligence for a given IOC.
 * Routes hash queries exclusively to VirusTotal /files.
 * Routes IP/domain queries to the full adapter stack.
 *
 * @param query   - The IOC string to query
 * @param iocType - The validated IOC type detected by the API route
 * @returns Promise<ThreatResult> with standardized threat intelligence data
 */
export async function getThreatIntel(query: string, iocType: IOCType): Promise<ThreatResult> {
  const useMockData = process.env.NEXT_PUBLIC_USE_MOCK_DATA === "true";

  if (useMockData) {
    return getMockDataForQuery(query, iocType);
  }

  const isHash = iocType === "md5" || iocType === "sha1" || iocType === "sha256";

  if (isHash) {
    return fetchHashIntel(query, iocType);
  }

  return fetchNetworkIntel(query, iocType);
}

/**
 * Hash-specific intelligence path.
 * Only VirusTotal /files is applicable — Shodan, Safe Browsing, and AbuseIPDB
 * do not support file hash queries.
 */
async function fetchHashIntel(hash: string, iocType: IOCType): Promise<ThreatResult> {
  const systemErrors: string[] = [];
  let hashData: HashData | null = null;

  try {
    hashData = await fetchVirusTotalHash(hash);
  } catch (error) {
    systemErrors.push(error instanceof Error ? error.message : "VirusTotal Hash: Unknown error");
  }

  const riskScore = calculateHashRiskScore(hashData);
  const verdict = riskScore >= 50 ? "MALICIOUS" : "SAFE";

  return {
    ip: hash,
    iocType,
    verdict,
    riskScore,
    hashData: hashData ?? undefined,
    data: {
      virusTotal: null,
      shodan: null,
      safeBrowsing: null,
      abuseIPDB: null,
    },
    systemErrors,
  };
}

/**
 * Network IOC (IP/domain) intelligence path using the full adapter stack.
 */
async function fetchNetworkIntel(query: string, iocType: IOCType): Promise<ThreatResult> {
  const systemErrors: string[] = [];
  const isIP = iocType === "ipv4";

  const [virusTotalResult, shodanResult, safeBrowsingResult, abuseIPDBResult] =
    await Promise.allSettled([
      isIP ? fetchVirusTotalIP(query) : fetchVirusTotalDomain(query),
      isIP ? fetchShodanData(query) : Promise.resolve(null),
      !isIP ? fetchSafeBrowsingData(query) : Promise.resolve(null),
      fetchAbuseIPDBData(query),
    ]);

  let virusTotalData: any = null;
  if (virusTotalResult.status === "fulfilled") {
    virusTotalData = virusTotalResult.value;
  } else {
    const error = virusTotalResult.reason;
    systemErrors.push(error instanceof Error ? error.message : "VirusTotal: Unknown error");
  }

  let shodanData: any = null;
  if (shodanResult.status === "fulfilled") {
    shodanData = shodanResult.value;
  } else {
    const error = shodanResult.reason;
    systemErrors.push(error instanceof Error ? error.message : "Shodan: Unknown error");
  }

  let safeBrowsingData: any = null;
  if (safeBrowsingResult.status === "fulfilled") {
    safeBrowsingData = safeBrowsingResult.value;
  } else {
    const error = safeBrowsingResult.reason;
    systemErrors.push(error instanceof Error ? error.message : "Google Safe Browsing: Unknown error");
  }

  let abuseIPDBData: any = null;
  if (abuseIPDBResult.status === "fulfilled") {
    abuseIPDBData = abuseIPDBResult.value;
  } else {
    const error = abuseIPDBResult.reason;
    systemErrors.push(error instanceof Error ? error.message : "AbuseIPDB: Unknown error");
  }

  const riskScore = calculateRiskScore(virusTotalData, shodanData, safeBrowsingData, abuseIPDBData);
  const verdict = riskScore >= 50 ? "MALICIOUS" : "SAFE";

  return {
    ip: query,
    iocType,
    verdict,
    riskScore,
    data: {
      virusTotal: virusTotalData,
      shodan: shodanData,
      safeBrowsing: safeBrowsingData,
      abuseIPDB: abuseIPDBData,
    },
    systemErrors,
  };
}

/**
 * Calculate risk score for a file hash based on VirusTotal detection ratio.
 */
function calculateHashRiskScore(hashData: HashData | null): number {
  if (!hashData || hashData.totalEngines === 0) {
    return 0;
  }

  const { maliciousCount, suspiciousCount, totalEngines } = hashData;
  return Math.round(((maliciousCount * 2 + suspiciousCount) / (totalEngines * 2)) * 100);
}

/**
 * Calculate overall risk score from available network intelligence sources.
 * Returns 0-100 score based on data quality and threat indicators.
 */
function calculateRiskScore(
  virusTotalData: any,
  shodanData: any,
  safeBrowsingData: any,
  abuseIPDBData: any
): number {
  const scores: number[] = [];

  if (virusTotalData?.data?.attributes) {
    const stats = virusTotalData.data.attributes.last_analysis_stats || {};
    const totalEngines =
      (stats.harmless || 0) +
      (stats.malicious || 0) +
      (stats.suspicious || 0) +
      (stats.undetected || 0);

    if (totalEngines > 0) {
      const vtScore = Math.round(
        ((stats.malicious * 2 + stats.suspicious) / totalEngines) * 100
      );
      scores.push(vtScore);
    }

    const reputation = virusTotalData.data.attributes.reputation || 0;
    if (reputation !== 0) {
      scores.push(Math.max(0, Math.min(100, 100 - reputation)));
    }
  }

  if (shodanData) {
    if (shodanData.vulns && Array.isArray(shodanData.vulns) && shodanData.vulns.length > 0) {
      scores.push(Math.min(100, shodanData.vulns.length * 15));
    }
    if (shodanData.honeyscore !== undefined) {
      scores.push(parseFloat(shodanData.honeyscore) * 100);
    }
  }

  if (safeBrowsingData) {
    if (!safeBrowsingData.safe && safeBrowsingData.matches?.length > 0) {
      const threatTypes: string[] = safeBrowsingData.threatTypes || [];
      let safeBrowsingScore = 0;
      for (const threatType of threatTypes) {
        if (threatType === "MALWARE") safeBrowsingScore = Math.max(safeBrowsingScore, 90);
        else if (threatType === "SOCIAL_ENGINEERING") safeBrowsingScore = Math.max(safeBrowsingScore, 85);
        else if (threatType === "UNWANTED_SOFTWARE") safeBrowsingScore = Math.max(safeBrowsingScore, 60);
        else if (threatType === "POTENTIALLY_HARMFUL_APPLICATION") safeBrowsingScore = Math.max(safeBrowsingScore, 50);
      }
      if (safeBrowsingScore > 0) scores.push(safeBrowsingScore);
    }
  }

  if (abuseIPDBData) {
    const abuseConfidence = abuseIPDBData.abuseConfidenceScore || 0;
    if (abuseIPDBData.isWhitelisted) {
      scores.push(0);
    } else if (abuseConfidence > 0) {
      scores.push(abuseConfidence);
      if ((abuseIPDBData.numDistinctUsers || 0) > 10) {
        scores.push(Math.min(100, abuseConfidence + 10));
      }
    }
    if (abuseIPDBData.usageType === "hosting" || abuseIPDBData.usageType === "hosting; vpn") {
      scores.push(Math.min(100, (abuseConfidence || 0) + 5));
    }
  }

  if (scores.length === 0) return 0;

  const maxScore = Math.max(...scores);
  const avgScore = scores.reduce((a, b) => a + b, 0) / scores.length;
  return Math.round(maxScore * 0.7 + avgScore * 0.3);
}
