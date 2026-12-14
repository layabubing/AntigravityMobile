import fs from 'node:fs';
import path from 'node:path';

function parseArgs(argv) {
  const out = {};
  for (let i = 0; i < argv.length; i += 1) {
    const key = argv[i];
    if (key.startsWith('--')) {
      const val = argv[i + 1];
      if (!val || val.startsWith('--')) {
        throw new Error(`Missing value for flag ${key}`);
      }
      out[key.slice(2)] = val;
      i += 1;
    }
  }
  return out;
}

const args = parseArgs(process.argv.slice(2));
const ipaPath = args['ipa'];
const version = args['version'] || '1.0.0';
const downloadUrl = args['download-url'];
const outputPath = args['output'] || 'source.json';
const bundleId = args['bundle-id'] || 'com.layabubing.antigravitymobile';
const website = args['website'] || 'https://github.com/layabubing/AntigravityMobile';

if (!ipaPath || !downloadUrl) {
  throw new Error(
    'Usage: node scripts/generate-altsource.mjs --ipa <path> --download-url <url> [--version <ver>] [--output <path>]',
  );
}

const stat = fs.statSync(ipaPath);
if (!stat.isFile()) {
  throw new Error(`IPA path is not a regular file: ${ipaPath}`);
}

const source = {
  name: 'AntigravityMobile Source',
  identifier: `${bundleId}.source`,
  subtitle: 'Control desktop Antigravity and monitor multi-account quotas',
  description: 'AltStore and SideStore source for AntigravityMobile iOS releases.',
  website,
  tintColor: '#2563EB',
  featuredApps: [bundleId],
  apps: [
    {
      name: 'AntigravityMobile',
      bundleIdentifier: bundleId,
      developerName: 'AntigravityMobile',
      subtitle: 'Desktop Antigravity remote control and quota monitor',
      localizedDescription:
        'Real-time multi-account Antigravity quota dashboard, live desktop conversation viewer and task dispatcher, and 7-day iOS certificate renewal tracker.',
      tintColor: '#2563EB',
      versions: [
        {
          version,
          date: new Date().toISOString(),
          localizedDescription: `AntigravityMobile v${version}`,
          downloadURL: downloadUrl,
          size: stat.size,
          minOSVersion: '16.0',
        },
      ],
      appPermissions: {
        entitlements: [],
        privacy: {
          NSCameraUsageDescription: 'Scan desktop bridge pairing QR codes',
          NSLocalNetworkUsageDescription: 'Connect to desktop Antigravity bridge over LAN',
        },
      },
    },
  ],
  news: [],
};

fs.mkdirSync(path.dirname(path.resolve(outputPath)), { recursive: true });
fs.writeFileSync(outputPath, `${JSON.stringify(source, null, 2)}\n`, 'utf8');
console.log(`Generated AltStore/SideStore source at ${outputPath} (IPA size: ${stat.size} bytes)`);
