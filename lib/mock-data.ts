/**
 * Mock Threat Intelligence Data
 * Multiple mock entries for testing different scenarios
 * Selection based on IOC hash for consistent but varied results
 */

import type { ThreatResult, IOCType } from "@/types/intel";

/**
 * Mock Data 1: HIGH RISK - Malicious Tor Exit Node (85/100)
 */
const mockHighRisk: ThreatResult = {
  ip: "",
  iocType: "ipv4",
  verdict: "MALICIOUS",
  riskScore: 85,
  data: {
    virusTotal: {
      data: {
        attributes: {
          as_owner: "TheHost LLC",
          country: "Russia",
          country_code: "RU",
          region: "Moscow",
          city: "Moscow",
          last_analysis_stats: {
            harmless: 42,
            malicious: 12,
            suspicious: 5,
            undetected: 9,
          },
          reputation: -92,
          last_https_certificate: {
            extensions: {
              subject_alternative_name: [
                "annamariepiratesdm.com",
              ],
            },
          },
        },
      },
    },
    shodan: {
      source: "internetdb",
      ports: [22, 80, 443],
      vulns: [
        "CVE-2024-39476", "CVE-2024-38473", "CVE-2024-42364", "CVE-2024-38476",
        "CVE-2024-24187", "CVE-2024-24795", "CVE-2024-44098", "CVE-2009-3249",
        "CVE-2025-19612", "CVE-2024-29937", "CVE-2009-0796", "CVE-2024-36673",
        "CVE-2013-4362", "CVE-2024-36476", "CVE-2013-4286", "CVE-2013-1862",
        "CVE-2011-3192", "CVE-2022-22720", "CVE-2017-9798", "CVE-2024-24786",
        "CVE-2017-3167", "CVE-2024-58472", "CVE-2025-33648", "CVE-2013-2249",
        "CVE-2021-40438", "CVE-2017-3941", "CVE-2013-4541", "CVE-2024-47252",
        "CVE-2011-8912", "CVE-2022-23943", "CVE-2022-26377", "CVE-2021-26691",
      ],
      honeyscore: 0.92,
    },
    safeBrowsing: {
      safe: false,
      checkedUrl: "https://annamariepiratesdm.com",
      matches: [
        { threatType: "MALWARE", platformType: "ANY_PLATFORM" },
        { threatType: "SOCIAL_ENGINEERING", platformType: "ANY_PLATFORM" },
      ],
      threatTypes: ["MALWARE", "SOCIAL_ENGINEERING"],
      platformTypes: ["ANY_PLATFORM", "ANY_PLATFORM"],
    },
    abuseIPDB: {
      ipAddress: "185.220.101.47",
      isPublic: true,
      ipVersion: 4,
      isWhitelisted: false,
      abuseConfidenceScore: 92,
      countryCode: "RU",
      usageType: "hosting",
      isp: "TheHost LLC",
      domain: "thehost.ru",
      numDistinctUsers: 47,
      totalReports: 156,
      lastReportedAt: new Date().toISOString(),
    },
  },
  systemErrors: [],
};

/**
 * Mock Data 2: MEDIUM RISK - Suspicious Server (58/100)
 */
const mockMediumRisk: ThreatResult = {
  ip: "",
  iocType: "ipv4",
  verdict: "MALICIOUS",
  riskScore: 58,
  data: {
    virusTotal: {
      data: {
        attributes: {
          as_owner: "DigitalOcean LLC",
          country: "United States",
          country_code: "US",
          region: "New York",
          city: "New York",
          last_analysis_stats: {
            harmless: 58,
            malicious: 4,
            suspicious: 2,
            undetected: 4,
          },
          reputation: -45,
          last_https_certificate: {
            extensions: {
              subject_alternative_name: [
                "suspicious-proxy.net",
                "crypto-miner-pool.io",
              ],
            },
          },
        },
      },
    },
    shodan: {
      source: "internetdb",
      ports: [22, 80, 443, 8080, 3306],
      vulns: [
        "CVE-2023-44487", "CVE-2022-22965", "CVE-2021-44228",
        "CVE-2020-1938", "CVE-2019-0708",
      ],
      honeyscore: 0.35,
    },
    safeBrowsing: {
      safe: false,
      checkedUrl: "https://suspicious-proxy.net",
      matches: [
        { threatType: "UNWANTED_SOFTWARE", platformType: "ANY_PLATFORM" },
      ],
      threatTypes: ["UNWANTED_SOFTWARE"],
      platformTypes: ["ANY_PLATFORM"],
    },
    abuseIPDB: {
      ipAddress: "159.89.123.45",
      isPublic: true,
      ipVersion: 4,
      isWhitelisted: false,
      abuseConfidenceScore: 45,
      countryCode: "US",
      usageType: "hosting",
      isp: "DigitalOcean LLC",
      domain: "digitalocean.com",
      numDistinctUsers: 12,
      totalReports: 23,
      lastReportedAt: new Date().toISOString(),
    },
  },
  systemErrors: [],
};

/**
 * Mock Data 3: LOW RISK - Minor Concerns (28/100)
 */
const mockLowRisk: ThreatResult = {
  ip: "",
  iocType: "ipv4",
  verdict: "SAFE",
  riskScore: 28,
  data: {
    virusTotal: {
      data: {
        attributes: {
          as_owner: "Amazon Web Services",
          country: "United States",
          country_code: "US",
          region: "Virginia",
          city: "Ashburn",
          last_analysis_stats: {
            harmless: 62,
            malicious: 1,
            suspicious: 1,
            undetected: 4,
          },
          reputation: 15,
          last_https_certificate: {
            extensions: {
              subject_alternative_name: [
                "api.example-service.com",
                "cdn.example-service.com",
              ],
            },
          },
        },
      },
    },
    shodan: {
      source: "internetdb",
      ports: [443, 80],
      vulns: [],
      honeyscore: 0.05,
    },
    safeBrowsing: {
      safe: true,
      checkedUrl: "https://api.example-service.com",
      matches: [],
      threatTypes: [],
      platformTypes: [],
    },
    abuseIPDB: {
      ipAddress: "52.1.2.3",
      isPublic: true,
      ipVersion: 4,
      isWhitelisted: false,
      abuseConfidenceScore: 15,
      countryCode: "US",
      usageType: "hosting",
      isp: "Amazon Web Services",
      domain: "amazonaws.com",
      numDistinctUsers: 2,
      totalReports: 3,
      lastReportedAt: new Date().toISOString(),
    },
  },
  systemErrors: [
    "Shodan InternetDB: 429 Too Many Requests - Rate limit exceeded",
  ],
};

/**
 * Mock Data 4: CLEAN - Safe IP (8/100)
 */
const mockClean: ThreatResult = {
  ip: "",
  iocType: "ipv4",
  verdict: "SAFE",
  riskScore: 8,
  data: {
    virusTotal: {
      data: {
        attributes: {
          as_owner: "Google LLC",
          country: "United States",
          country_code: "US",
          region: "California",
          city: "Mountain View",
          last_analysis_stats: {
            harmless: 67,
            malicious: 0,
            suspicious: 0,
            undetected: 1,
          },
          reputation: 85,
          last_https_certificate: {
            extensions: {
              subject_alternative_name: [
                "*.google.com",
                "google.com",
                "*.googleapis.com",
              ],
            },
          },
        },
      },
    },
    shodan: {
      source: "internetdb",
      ports: [443, 80],
      vulns: [],
      honeyscore: 0.0,
    },
    safeBrowsing: {
      safe: true,
      checkedUrl: "https://google.com",
      matches: [],
      threatTypes: [],
      platformTypes: [],
    },
    abuseIPDB: {
      ipAddress: "172.217.164.110",
      isPublic: true,
      ipVersion: 4,
      isWhitelisted: true,
      abuseConfidenceScore: 0,
      countryCode: "US",
      usageType: "hosting",
      isp: "Google LLC",
      domain: "google.com",
      numDistinctUsers: 0,
      totalReports: 0,
      lastReportedAt: null,
    },
  },
  systemErrors: [],
};

// ---------------------------------------------------------------------------
// Hash IOC Mock Entries
// ---------------------------------------------------------------------------

/**
 * Mock Hash 1: MALICIOUS - Known ransomware sample (91/100)
 * Represents a heavily-detected malware binary.
 * EICAR test file hash: 44d88612fea8a8f36de82e1278abb02f (MD5)
 */
const mockHashMalicious: ThreatResult = {
  ip: "",
  iocType: "md5",
  verdict: "MALICIOUS",
  riskScore: 91,
  hashData: {
    fileName: "payload_x64.exe",
    meaningfulName: "WannaCry Ransomware",
    fileType: "Win32 EXE",
    fileSize: 3723264,
    detectionStats: {
      malicious: 68,
      suspicious: 4,
      undetected: 3,
      harmless: 0,
    },
    totalEngines: 75,
    maliciousCount: 68,
    suspiciousCount: 4,
    popularThreatClassification: "Ransom.WannaCry",
  },
  data: {
    virusTotal: null,
    shodan: null,
    safeBrowsing: null,
    abuseIPDB: null,
  },
  systemErrors: [],
};

/**
 * Mock Hash 2: SUSPICIOUS - Packed/obfuscated binary, partial detections (52/100)
 * Represents a borderline file that some engines flag but others miss.
 */
const mockHashSuspicious: ThreatResult = {
  ip: "",
  iocType: "sha256",
  verdict: "MALICIOUS",
  riskScore: 52,
  hashData: {
    fileName: "installer_setup.exe",
    meaningfulName: "Suspicious Packer",
    fileType: "Win32 EXE",
    fileSize: 512000,
    detectionStats: {
      malicious: 8,
      suspicious: 14,
      undetected: 48,
      harmless: 0,
    },
    totalEngines: 70,
    maliciousCount: 8,
    suspiciousCount: 14,
    popularThreatClassification: "Trojan.GenericKD",
  },
  data: {
    virusTotal: null,
    shodan: null,
    safeBrowsing: null,
    abuseIPDB: null,
  },
  systemErrors: [],
};

/**
 * Mock Hash 3: CLEAN - Verified benign binary (3/100)
 * Represents a known-good file with near-universal clean verdict.
 * EICAR test file SHA1: 3395856ce81f2b7382dee72602f798b642f14d8
 */
const mockHashClean: ThreatResult = {
  ip: "",
  iocType: "sha1",
  verdict: "SAFE",
  riskScore: 3,
  hashData: {
    fileName: "putty.exe",
    meaningfulName: "PuTTY SSH Client",
    fileType: "Win32 EXE",
    fileSize: 1647616,
    detectionStats: {
      malicious: 1,
      suspicious: 1,
      undetected: 4,
      harmless: 65,
    },
    totalEngines: 71,
    maliciousCount: 1,
    suspiciousCount: 1,
    popularThreatClassification: null,
  },
  data: {
    virusTotal: null,
    shodan: null,
    safeBrowsing: null,
    abuseIPDB: null,
  },
  systemErrors: [],
};

// ---------------------------------------------------------------------------
// Helper utilities
// ---------------------------------------------------------------------------

function hashString(str: string): number {
  let hash = 0;
  for (let i = 0; i < str.length; i++) {
    const char = str.charCodeAt(i);
    hash = ((hash << 5) - hash) + char;
    hash = hash & hash;
  }
  return Math.abs(hash);
}

// ---------------------------------------------------------------------------
// AbuseIPDB scenarios (network IOC only)
// ---------------------------------------------------------------------------

const abuseIPDBVeryHighRisk = {
  isPublic: true, ipVersion: 4, isWhitelisted: false,
  abuseConfidenceScore: 95, countryCode: "RU", countryName: "Russia",
  usageType: "hosting", isp: "DarkNet Provider LLC", domain: null,
  numDistinctUsers: 85, totalReports: 234,
  lastReportedAt: new Date(Date.now() - 2 * 86400000).toISOString(),
};
const abuseIPDBHighRisk = {
  isPublic: true, ipVersion: 4, isWhitelisted: false,
  abuseConfidenceScore: 78, countryCode: "CN", countryName: "China",
  usageType: "hosting", isp: "Tencent Cloud Computing", domain: null,
  numDistinctUsers: 52, totalReports: 127,
  lastReportedAt: new Date(Date.now() - 5 * 86400000).toISOString(),
};
const abuseIPDBMediumRisk = {
  isPublic: true, ipVersion: 4, isWhitelisted: false,
  abuseConfidenceScore: 42, countryCode: "NL", countryName: "Netherlands",
  usageType: "hosting", isp: "DigitalOcean LLC", domain: null,
  numDistinctUsers: 18, totalReports: 48,
  lastReportedAt: new Date(Date.now() - 12 * 86400000).toISOString(),
};
const abuseIPDBLowRisk = {
  isPublic: true, ipVersion: 4, isWhitelisted: false,
  abuseConfidenceScore: 12, countryCode: "US", countryName: "United States",
  usageType: "hosting", isp: "Amazon Web Services", domain: null,
  numDistinctUsers: 3, totalReports: 6,
  lastReportedAt: new Date(Date.now() - 45 * 86400000).toISOString(),
};
const abuseIPDBClean = {
  isPublic: true, ipVersion: 4, isWhitelisted: true,
  abuseConfidenceScore: 0, countryCode: "US", countryName: "United States",
  usageType: "hosting", isp: "Google LLC", domain: "google.com",
  numDistinctUsers: 0, totalReports: 0, lastReportedAt: null,
};

const abuseIPDBMockEntries = [
  abuseIPDBVeryHighRisk,
  abuseIPDBHighRisk,
  abuseIPDBMediumRisk,
  abuseIPDBLowRisk,
  abuseIPDBClean,
];

function getAbuseIPDBMockData(query: string): any {
  const index = hashString(query) % abuseIPDBMockEntries.length;
  const selected = abuseIPDBMockEntries[index];
  const isIP = /^(\d{1,3}\.){3}\d{1,3}$/.test(query);

  if (isIP) {
    return { ...selected, ipAddress: query };
  }

  const cleanDomain = query.replace(/^https?:\/\//, "").replace(/\/.*$/, "");
  const domainHash = hashString(cleanDomain);
  const fakeIP = `192.168.${(domainHash % 254) + 1}.${((domainHash * 7) % 254) + 1}`;
  return { ...selected, ipAddress: fakeIP, originalDomain: cleanDomain, resolvedIP: fakeIP };
}

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

const networkMockEntries: ThreatResult[] = [
  mockHighRisk,
  mockMediumRisk,
  mockLowRisk,
  mockClean,
];

const hashMockEntries: ThreatResult[] = [
  mockHashMalicious,
  mockHashSuspicious,
  mockHashClean,
];

/**
 * Return mock data for the given query, correctly routing hash vs network IOCs.
 * Hash queries always get hash-specific mock data with realistic file metadata.
 */
export function getMockDataForQuery(query: string, iocType: IOCType): ThreatResult {
  const isHash = iocType === "md5" || iocType === "sha1" || iocType === "sha256";

  if (isHash) {
    const index = hashString(query) % hashMockEntries.length;
    const selected = hashMockEntries[index];
    return { ...selected, ip: query, iocType };
  }

  const index = hashString(query) % networkMockEntries.length;
  const selected = networkMockEntries[index];

  let safeBrowsingData = selected.data.safeBrowsing;
  if (safeBrowsingData) {
    safeBrowsingData = {
      ...safeBrowsingData,
      checkedUrl: query.includes("http://") || query.includes("https://")
        ? query
        : `https://${query}`,
    };
  }

  const abuseIPDBData = getAbuseIPDBMockData(query);

  return {
    ...selected,
    ip: query,
    iocType,
    data: {
      ...selected.data,
      shodan: selected.data.shodan ? { ...selected.data.shodan, ip: query } : null,
      safeBrowsing: safeBrowsingData,
      abuseIPDB: abuseIPDBData,
    },
  };
}

// Legacy export for backwards compatibility
export const mockThreatData = mockHighRisk;
