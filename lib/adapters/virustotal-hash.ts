/**
 * VirusTotal File Hash Adapter
 * Handles file hash lookups against the VirusTotal v3 /files endpoint
 * Throws descriptive errors for service layer error collection
 */

import type { HashData } from "@/types/intel";

interface VTFileAttributes {
  name?: string;
  meaningful_name?: string;
  type_description?: string;
  type_tag?: string;
  size?: number;
  last_analysis_stats?: {
    malicious: number;
    suspicious: number;
    undetected: number;
    harmless: number;
  };
  popular_threat_classification?: {
    suggested_threat_label?: string;
  };
}

interface VTFileResponse {
  data?: {
    attributes?: VTFileAttributes;
  };
}

/**
 * Fetches file hash intelligence from VirusTotal using the /files endpoint.
 * Supports MD5, SHA1, and SHA256 hashes.
 * Returns null when the hash is not found in the VT corpus (404).
 */
export async function fetchVirusTotalHash(hash: string): Promise<HashData | null> {
  const apiKey = process.env.VIRUSTOTAL_API_KEY;

  if (!apiKey) {
    throw new Error("VirusTotal API: API key not configured");
  }

  const endpoint = `https://www.virustotal.com/api/v3/files/${hash}`;

  let response: Response;
  try {
    response = await fetch(endpoint, {
      headers: { "x-apikey": apiKey },
    });
  } catch (error) {
    throw new Error(`VirusTotal Hash API: Network error - ${error instanceof Error ? error.message : "Unknown"}`);
  }

  if (!response.ok) {
    if (response.status === 404) {
      return null; // Hash not in VT corpus - not an error
    }
    if (response.status === 403) {
      throw new Error("VirusTotal Hash API: 403 Forbidden - Invalid API key or insufficient permissions");
    }
    if (response.status === 429) {
      throw new Error("VirusTotal Hash API: 429 Too Many Requests - Rate limit exceeded");
    }
    throw new Error(`VirusTotal Hash API: ${response.status} ${response.statusText}`);
  }

  const json: VTFileResponse = await response.json();
  const attrs = json.data?.attributes;

  if (!attrs) {
    return null;
  }

  const stats = attrs.last_analysis_stats ?? {
    malicious: 0,
    suspicious: 0,
    undetected: 0,
    harmless: 0,
  };

  const totalEngines =
    stats.malicious + stats.suspicious + stats.undetected + stats.harmless;

  return {
    fileName: attrs.name ?? null,
    meaningfulName: attrs.meaningful_name ?? null,
    fileType: attrs.type_description ?? attrs.type_tag ?? null,
    fileSize: attrs.size ?? null,
    detectionStats: stats,
    totalEngines,
    maliciousCount: stats.malicious,
    suspiciousCount: stats.suspicious,
    popularThreatClassification:
      attrs.popular_threat_classification?.suggested_threat_label ?? null,
  };
}
