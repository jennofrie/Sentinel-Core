/**
 * Threat Intelligence Data Contract
 * Standardized interface for aggregated threat intelligence results
 */

export type ThreatVerdict = "SAFE" | "MALICIOUS";

export type IOCType = "ipv4" | "domain" | "md5" | "sha1" | "sha256";

export interface HashDetectionStats {
  malicious: number;
  suspicious: number;
  undetected: number;
  harmless: number;
}

export interface HashData {
  /** File name as reported by VirusTotal */
  fileName: string | null;
  /** Meaningful/common name for the file */
  meaningfulName: string | null;
  /** MIME type or file type string */
  fileType: string | null;
  /** File size in bytes */
  fileSize: number | null;
  /** Per-category engine detection counts */
  detectionStats: HashDetectionStats;
  /** Total number of engines that scanned the file */
  totalEngines: number;
  /** Number of engines flagging as malicious */
  maliciousCount: number;
  /** Number of engines flagging as suspicious */
  suspiciousCount: number;
  /** Popular threat classification label (e.g. "Trojan.GenericKD") */
  popularThreatClassification: string | null;
}

export interface ThreatResult {
  /** The queried IP address, domain, or file hash */
  ip: string;
  /** The type of IOC that was queried */
  iocType: IOCType;
  /** Overall verdict based on risk assessment */
  verdict: ThreatVerdict;
  /** Overall risk score (0-100) */
  riskScore: number;
  /** File hash analysis data (only present for hash IOC types) */
  hashData?: HashData;
  /** Raw data from various intelligence sources */
  data: {
    /** VirusTotal API response data (can be null if failed) */
    virusTotal: any;
    /** Shodan API response data (can be null if failed) */
    shodan: any;
    /** Google Safe Browsing API response data (can be null if failed) */
    safeBrowsing: any;
    /** AbuseIPDB API response data (can be null if failed) */
    abuseIPDB: any;
  };
  /** System errors encountered during data collection (Black Box Recorder) */
  systemErrors: string[];
}
