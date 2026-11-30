import { writeFileSync } from 'node:fs';
import { commandRunner } from '../nightly.js';
import { cli, repoRoot } from '../release-data.js';
import { collectRetentionReport, summarizeRetention } from '../retention.js';

cli(import.meta.url, (args) => {
  if (args.length !== 1) {
    console.error('Usage: retention-report <json-output>');
    return 2;
  }
  const report = collectRetentionReport(repoRoot, commandRunner(repoRoot));
  writeFileSync(args[0], JSON.stringify(report, null, 2) + '\n');
  process.stdout.write(summarizeRetention(report));
  return 0;
});
